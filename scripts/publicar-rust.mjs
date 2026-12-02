// Publica una versión de Colmena (Rust) en las releases de este repositorio (`npm run publicar:rust`, con GH_TOKEN). La
// de Electron se publica en colmena-releases, que es donde buscan las apps instaladas. Las apps del modo real leen el
// `latest.json` de la release fija `colmena`, que se cambia recién al final, con la versión ya subida y publicada. Las de
// modo espejo miran otra, `rust`, donde no se publica nada: si vieran esta, se actualizarían al modo real sin que nadie
// lo decida.
//
// El instalador se firma con la clave de Colmena (Rust), en `%USERPROFILE%\.tauri\colmena-rust.key`
// (o la ruta de COLMENA_RUST_KEY). Si tiene contraseña, va en TAURI_SIGNING_PRIVATE_KEY_PASSWORD. Para elegir la clave no
// sirve TAURI_SIGNING_PRIVATE_KEY: Tauri también acepta ahí la clave misma, y el script se la pasa a Tauri como ruta. Sin
// esa clave, las apps instaladas no aceptan versiones nuevas.
import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { buildReal } from './instalador-real.mjs'

const API = 'https://api.github.com'
const UPLOADS = 'https://uploads.github.com'
const OWNER = 'edlazo'
const REPO = 'Colmena'

/** La release fija con el `latest.json` que leen las apps del modo real (`endpoints` de tauri.real.conf.json). */
export const CHANNEL_TAG = 'colmena'

/** Prerelease y nunca "la última": hasta el cambio, la versión para todos es la de Electron. */
const HIDDEN = { prerelease: true, make_latest: 'false' }

/** Las releases que GitHub da por página, lo más que deja. */
const PAGE = 100

async function github(fetchFn, token, method, url, body, contentType = 'application/json') {
  const res = await fetchFn(url.startsWith('http') ? url : `${API}${url}`, {
    method,
    headers: { Authorization: `Bearer ${token}`, Accept: 'application/vnd.github+json', 'X-GitHub-Api-Version': '2022-11-28', 'Content-Type': contentType },
    // Los archivos que se suben van tal cual; los datos para la API, como JSON.
    body: body === undefined || typeof body === 'string' || Buffer.isBuffer(body) ? body : JSON.stringify(body)
  })
  if (!res.ok) throw new Error(`GitHub respondió ${res.status} a ${method} ${url}: ${await res.text()}`)
  return res.status === 204 ? null : res.json()
}

/** Busca la release del tag; si no existe, la crea como prerelease, en borrador si se pide. Se buscan todas las páginas:
 * la fija `rust` es de las primeras y queda cada vez más atrás. Se listan en vez de pedirla por tag porque un borrador
 * todavía no tiene tag. */
export async function prepareRelease({ fetchFn = fetch, token, tag, name, draft }) {
  for (let page = 1; ; page++) {
    const releases = await github(fetchFn, token, 'GET', `/repos/${OWNER}/${REPO}/releases?per_page=${PAGE}&page=${page}`)
    const existing = releases.find((r) => r.tag_name === tag)
    if (existing) return existing
    if (releases.length < PAGE) break
  }
  return github(fetchFn, token, 'POST', `/repos/${OWNER}/${REPO}/releases`, { tag_name: tag, name, draft, ...HIDDEN })
}

/** Sube un archivo a la release; si ya estaba (una publicación cortada a medias), lo reemplaza. */
export async function uploadAsset({ fetchFn = fetch, token, release, name, data, contentType }) {
  const old = (release.assets ?? []).find((a) => a.name === name)
  if (old) await github(fetchFn, token, 'DELETE', `/repos/${OWNER}/${REPO}/releases/assets/${old.id}`)
  const url = `${UPLOADS}/repos/${OWNER}/${REPO}/releases/${release.id}/assets?name=${encodeURIComponent(name)}`
  return github(fetchFn, token, 'POST', url, data, contentType)
}

/** Reemplaza un archivo que las apps leen: el nuevo se sube con otro nombre y toma el suyo recién al borrar el viejo,
 * así falta solo un instante y no lo que tarda en subir. */
export async function replaceAsset({ fetchFn = fetch, token, release, name, data, contentType }) {
  const uploaded = await uploadAsset({ fetchFn, token, release, name: `${name}.nuevo`, data, contentType })
  const old = (release.assets ?? []).find((a) => a.name === name)
  if (old) await github(fetchFn, token, 'DELETE', `/repos/${OWNER}/${REPO}/releases/assets/${old.id}`)
  return github(fetchFn, token, 'PATCH', `/repos/${OWNER}/${REPO}/releases/assets/${uploaded.id}`, { name })
}

/** Publica el borrador, sin dejar de ser prerelease, con el tag en el commit del que se armó. */
export async function publishRelease({ fetchFn = fetch, token, release, commit }) {
  if (!release.draft) return release
  return github(fetchFn, token, 'PATCH', `/repos/${OWNER}/${REPO}/releases/${release.id}`, { draft: false, target_commitish: commit, ...HIDDEN })
}

/** Corta si lo que se va a armar no es un commit que esté en GitHub: cada versión tiene que tener su código a la vista. */
export async function checkSource({ fetchFn = fetch, token, commit, changes }) {
  if (changes) throw new Error('Hay cambios sin commitear: la versión no sería la del commit.')
  try {
    await github(fetchFn, token, 'GET', `/repos/${OWNER}/${REPO}/commits/${commit}`)
  } catch (err) {
    throw new Error(`No se pudo comprobar que el commit ${commit} esté subido a ${OWNER}/${REPO}.`, { cause: err })
  }
}

/** Firma algo cualquiera: si la contraseña falta o no es, se sabe antes de crear la release y de armar. */
export function checkKey(key) {
  const dir = mkdtempSync(join(tmpdir(), 'colmena-firma-'))
  try {
    const file = join(dir, 'prueba')
    writeFileSync(file, '')
    const { TAURI_SIGNING_PRIVATE_KEY: _, ...env } = process.env
    const signed = spawnSync(`npx tauri signer sign --private-key-path "${key}" "${file}"`, { stdio: 'ignore', shell: true, env })
    if (signed.status !== 0) throw new Error(`No se pudo firmar con ${key}. Si tiene contraseña, va en TAURI_SIGNING_PRIVATE_KEY_PASSWORD.`)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

/** De dónde se baja el instalador de una release ya publicada. No sirve la dirección que da GitHub al subirlo: con la
 * release en borrador es una provisoria (`untagged-…`), que deja de andar al publicarla. */
export const installerUrl = (release, name) => `https://github.com/${OWNER}/${REPO}/releases/download/${release.tag_name}/${encodeURIComponent(name)}`

/** El `latest.json` que lee el actualizador de Tauri. */
export function manifest({ version, signature, url, date = new Date() }) {
  return { version, notes: '', pub_date: date.toISOString(), platforms: { 'windows-x86_64': { signature, url } } }
}

async function main() {
  const token = process.env.GH_TOKEN
  if (!token) throw new Error('Falta GH_TOKEN: un token de GitHub que pueda escribir en edlazo/Colmena.')
  const key = process.env.COLMENA_RUST_KEY ?? join(homedir(), '.tauri', 'colmena-rust.key')
  if (!existsSync(key) || !existsSync(`${key}.pub`)) throw new Error(`Falta la clave de firma de Colmena (Rust) en ${key}.`)
  const conf = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
  // Una versión firmada con otra clave no la acepta ninguna app instalada.
  if (readFileSync(`${key}.pub`, 'utf8').trim() !== conf.plugins.updater.pubkey) {
    throw new Error(`La clave ${key} no es la de tauri.conf.json: las apps instaladas no aceptarían la versión.`)
  }
  checkKey(key)
  const version = conf.version
  const git = (...args) => execFileSync('git', args, { cwd: fileURLToPath(new URL('..', import.meta.url)), encoding: 'utf8' }).trim()
  const commit = git('rev-parse', 'HEAD')
  await checkSource({ token, commit, changes: git('status', '--porcelain') })

  const release = await prepareRelease({ token, tag: `rust-v${version}`, name: `Colmena (Rust) ${version}`, draft: true })
  console.log(`Release ${release.tag_name} lista para subir (${release.draft ? 'borrador' : 'ya publicada'}).`)

  // Se publica la del modo real: es la que tienen instalada las personas. Si falla, la release queda como borrador.
  const installer = await buildReal({ key })
  const signature = readFileSync(`${installer}.sig`, 'utf8').trim()
  // Sin espacios ni paréntesis: GitHub los cambia en el nombre de los archivos.
  const asset = await uploadAsset({ token, release, name: `Colmena-Rust_${version}_x64-setup.exe`, data: readFileSync(installer), contentType: 'application/octet-stream' })
  const published = await publishRelease({ token, release, commit })
  console.log(`Publicada: ${published.html_url}`)

  const channel = await prepareRelease({ token, tag: CHANNEL_TAG, name: 'Colmena: canal de versiones', draft: false })
  const latest = JSON.stringify(manifest({ version, signature, url: installerUrl(published, asset.name) }), null, 2)
  await replaceAsset({ token, release: channel, name: 'latest.json', data: latest, contentType: 'application/json' })
  console.log(`Las apps de Colmena (Rust) ya ven la ${version}.`)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((err) => {
    console.error(err instanceof Error ? err.message : err)
    process.exit(1)
  })
}
