// Publica una versión de Colmena en el repositorio de releases (`npm run publicar`, con GH_TOKEN).
// electron-builder sube en paralelo y a veces intenta crear la release dos veces, y quedan archivos
// afuera. Por eso la release se crea antes como borrador y se publica recién al final.
import { spawnSync } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'

const API = 'https://api.github.com'

/** Hace un pedido a la API de GitHub y devuelve el JSON; un estado de error corta todo. */
async function github(fetchFn, token, method, path, body) {
  const res = await fetchFn(`${API}${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}`, Accept: 'application/vnd.github+json', 'X-GitHub-Api-Version': '2022-11-28' },
    body: body ? JSON.stringify(body) : undefined
  })
  if (!res.ok) throw new Error(`GitHub respondió ${res.status} a ${method} ${path}: ${await res.text()}`)
  return res.json()
}

/** Busca la release de la versión; si no existe, la crea como borrador. Si ya está publicada, corta: la versión de
 * package.json no se subió, y electron-builder no la reemplaza (lo que armó no le llega a nadie). */
export async function prepareRelease({ fetchFn = fetch, token, owner, repo, version }) {
  const tag = `v${version}`
  const releases = await github(fetchFn, token, 'GET', `/repos/${owner}/${repo}/releases?per_page=100`)
  const existing = releases.find((r) => r.tag_name === tag)
  if (existing && !existing.draft) throw new Error(`La ${version} ya está publicada: subí "version" en package.json.`)
  if (existing) return existing
  return github(fetchFn, token, 'POST', `/repos/${owner}/${repo}/releases`, { tag_name: tag, name: version, draft: true })
}

/** Publica el borrador, con los archivos ya subidos. Una que ya estaba publicada queda igual. */
export async function publishRelease({ fetchFn = fetch, token, owner, repo, release }) {
  if (!release.draft) return release
  return github(fetchFn, token, 'PATCH', `/repos/${owner}/${repo}/releases/${release.id}`, { draft: false })
}

/** Las variables del cliente de Google que faltan. Sin ellas, la versión sale sin Google Calendar y sin avisar. */
export function missingGoogleEnv(env) {
  return ['MAIN_VITE_GOOGLE_CLIENT_ID', 'MAIN_VITE_GOOGLE_CLIENT_SECRET'].filter((name) => !env[name])
}

/** Cómo se arma y se sube la versión. */
export const builderCommand = (relevo) => `npx electron-builder --win --publish always${relevo ? ' --config scripts/relevo.config.cjs' : ''}`

async function main() {
  // Las mismas que toma electron-vite al armar la app: .env.local y las del entorno.
  const { loadEnv } = await import('vite')
  const missing = missingGoogleEnv(loadEnv('production', fileURLToPath(new URL('..', import.meta.url)), 'MAIN_VITE_'))
  if (missing.length > 0) throw new Error(`Falta ${missing.join(' y ')} en .env.local: la versión saldría sin Google Calendar.`)

  // La última versión de Electron: lleva adentro el instalador de la Colmena de Rust (relevo.mjs).
  const relevo = process.argv.includes('--relevo')
  const token = process.env.GH_TOKEN
  if (!token) throw new Error('Falta GH_TOKEN: un token de GitHub que pueda escribir en el repositorio de releases.')
  const pkg = JSON.parse(await readFile(new URL('../package.json', import.meta.url), 'utf8'))
  const { owner, repo } = pkg.build.publish
  const options = { token, owner, repo, version: pkg.version }

  const release = await prepareRelease(options)
  console.log(`Release ${release.tag_name} lista para subir.`)

  if (relevo) await (await import('./relevo.mjs')).prepareRelevo()
  // En un solo texto: con shell, Node avisa (DEP0190) si los argumentos van aparte.
  const built = spawnSync(builderCommand(relevo), { stdio: 'inherit', shell: true })
  if (built.status !== 0) throw new Error('electron-builder falló: la release queda como borrador y se puede volver a correr.')

  const published = await publishRelease({ ...options, release })
  console.log(`Publicada: ${published.html_url}`)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((err) => {
    console.error(err instanceof Error ? err.message : err)
    process.exit(1)
  })
}
