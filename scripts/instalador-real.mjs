// Arma el instalador de la Colmena de Rust que reemplaza a la de Electron (`npm run instalador:real`): con el modo real,
// el nombre "Colmena" y el cliente de Google adentro (src-tauri/tauri.real.conf.json). Armarlo no le pide nada a MIeL;
// instalarlo y abrirlo, sí, con la cuenta de esa PC.
//
// El ejecutable se llama `colmena-rust.exe`: los instaladores de la de Electron cierran los procesos por su nombre, y
// cerrarían también a `colmena.exe`. El identificador tampoco es el de la de modo espejo: con el mismo, en una PC con las
// dos solo se abriría la primera, y desinstalar una le sacaría a la otra el inicio con Windows.
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { writeNotices } from './licencias.mjs'
import { missingGoogleEnv } from './publicar.mjs'

const ROOT = fileURLToPath(new URL('..', import.meta.url))

/** La configuración del modo real. Con `sign`, además firma el instalador para el actualizador. */
export function realConfig({ sign = false } = {}) {
  const real = JSON.parse(readFileSync(new URL('../src-tauri/tauri.real.conf.json', import.meta.url), 'utf8'))
  return sign ? { ...real, bundle: { ...real.bundle, createUpdaterArtifacts: true } } : real
}

/** El cliente de Google, con los nombres que toma Rust al compilar. */
export function googleForRust(env) {
  const missing = missingGoogleEnv(env)
  if (missing.length > 0) throw new Error(`Falta ${missing.join(' y ')} en .env.local: la versión saldría sin Google Calendar.`)
  return { COLMENA_GOOGLE_ID: env.MAIN_VITE_GOOGLE_CLIENT_ID, COLMENA_GOOGLE_SECRET: env.MAIN_VITE_GOOGLE_CLIENT_SECRET }
}

/** Dónde queda el instalador. */
export function realInstaller() {
  const { version } = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
  return join(ROOT, 'src-tauri', 'target', 'release', 'bundle', 'nsis', `${realConfig().productName}_${version}_x64-setup.exe`)
}

/** Arma el instalador y devuelve dónde quedó. `key` es la clave para firmarlo. */
export async function buildReal({ key } = {}) {
  const { loadEnv } = await import('vite')
  const google = googleForRust(loadEnv('production', ROOT, 'MAIN_VITE_'))
  writeNotices({ rust: true })
  const config = join(mkdtempSync(join(tmpdir(), 'colmena-real-')), 'real.json')
  writeFileSync(config, JSON.stringify(realConfig({ sign: Boolean(key) })))
  const env = { ...process.env, ...google, ...(key ? { TAURI_SIGNING_PRIVATE_KEY: key } : {}) }
  const built = spawnSync(`npx tauri build --config "${config}"`, { stdio: 'inherit', shell: true, cwd: ROOT, env })
  if (built.status !== 0) throw new Error('tauri build falló.')
  return realInstaller()
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  buildReal().then(
    (installer) => console.log(`Instalador: ${installer}`),
    (err) => {
      console.error(err instanceof Error ? err.message : err)
      process.exit(1)
    }
  )
}
