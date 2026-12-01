// Publica una versión de Colmena (Rust) en el repositorio de releases (`npm run publicar:rust`, con GH_TOKEN). Va en el
// mismo repositorio que la de Electron, pero como prerelease: la Colmena de Electron busca la última release que no es
// prerelease, así que nunca la ve. Las apps de Rust leen el `latest.json` de la release fija `rust`, que se cambia
// recién al final, con la versión ya subida y publicada.
//
// El instalador se firma con la clave de Colmena (Rust), sin contraseña, en `%USERPROFILE%\.tauri\colmena-rust.key`
// (o la ruta de COLMENA_RUST_KEY). TAURI_SIGNING_PRIVATE_KEY no sirve para elegirla: Tauri también acepta ahí la clave
// misma, y el script se la pasa a Tauri como ruta. Sin esa clave, las apps instaladas no aceptan versiones nuevas.
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const API = 'https://api.github.com'
const UPLOADS = 'https://uploads.github.com'
const OWNER = 'edlazo'
const REPO = 'colmena-releases'

/** La release fija con el `latest.json` que leen las apps (`plugins.updater.endpoints` de tauri.conf.json). */
export const CHANNEL_TAG = 'rust'

/** Prerelease y nunca "la última": así la Colmena de Electron no la toma por una versión suya. */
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

/** Publica el borrador, sin dejar de ser prerelease. */
export async function publishRelease({ fetchFn = fetch, token, release }) {
  if (!release.draft) return release
  return github(fetchFn, token, 'PATCH', `/repos/${OWNER}/${REPO}/releases/${release.id}`, { draft: false, ...HIDDEN })
}

/** El `latest.json` que lee el actualizador de Tauri. */
export function manifest({ version, signature, url, date = new Date() }) {
  return { version, notes: '', pub_date: date.toISOString(), platforms: { 'windows-x86_64': { signature, url } } }
}

async function main() {
  const token = process.env.GH_TOKEN
  if (!token) throw new Error('Falta GH_TOKEN: un token de GitHub que pueda escribir en el repositorio de releases.')
  const key = process.env.COLMENA_RUST_KEY ?? join(homedir(), '.tauri', 'colmena-rust.key')
  if (!existsSync(key) || !existsSync(`${key}.pub`)) throw new Error(`Falta la clave de firma de Colmena (Rust) en ${key}.`)
  const conf = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
  // Una versión firmada con otra clave no la acepta ninguna app instalada.
  if (readFileSync(`${key}.pub`, 'utf8').trim() !== conf.plugins.updater.pubkey) {
    throw new Error(`La clave ${key} no es la de tauri.conf.json: las apps instaladas no aceptarían la versión.`)
  }
  const version = conf.version

  const release = await prepareRelease({ token, tag: `rust-v${version}`, name: `Colmena (Rust) ${version}`, draft: true })
  console.log(`Release ${release.tag_name} lista para subir (${release.draft ? 'borrador' : 'ya publicada'}).`)

  // Solo al publicar se firma: `npm run instalador:rust` arma el instalador sin la clave.
  const config = join(mkdtempSync(join(tmpdir(), 'colmena-publicar-')), 'firmar.json')
  writeFileSync(config, JSON.stringify({ bundle: { createUpdaterArtifacts: true } }))
  const built = spawnSync(`npx tauri build --config "${config}"`, { stdio: 'inherit', shell: true, env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: key } })
  if (built.status !== 0) throw new Error('tauri build falló: la release queda como borrador y se puede volver a correr.')

  const installer = fileURLToPath(new URL(`../src-tauri/target/release/bundle/nsis/${conf.productName}_${version}_x64-setup.exe`, import.meta.url))
  const signature = readFileSync(`${installer}.sig`, 'utf8').trim()
  // Sin espacios ni paréntesis: GitHub los cambia en el nombre de los archivos.
  const asset = await uploadAsset({ token, release, name: `Colmena-Rust_${version}_x64-setup.exe`, data: readFileSync(installer), contentType: 'application/octet-stream' })
  const published = await publishRelease({ token, release })
  console.log(`Publicada: ${published.html_url}`)

  const channel = await prepareRelease({ token, tag: CHANNEL_TAG, name: 'Colmena (Rust): canal de versiones', draft: false })
  const latest = JSON.stringify(manifest({ version, signature, url: asset.browser_download_url }), null, 2)
  await replaceAsset({ token, release: channel, name: 'latest.json', data: latest, contentType: 'application/json' })
  console.log(`Las apps de Colmena (Rust) ya ven la ${version}.`)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main().catch((err) => {
    console.error(err instanceof Error ? err.message : err)
    process.exit(1)
  })
}
