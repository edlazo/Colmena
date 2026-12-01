// Servidor de versiones falso para desarrollo: imita el canal de Colmena (Rust) en colmena-releases (el `latest.json`
// y el instalador) en esta PC, para probar las actualizaciones sin publicar nada. `npm run dev:actualizaciones` lo
// abre y abre Colmena (Rust) con `npm run dev:rust`, que busca acá en vez de en GitHub.
//
// Cada vez arma una clave de firma nueva y un instalador de mentira: alcanza para buscar, bajar y revisar la firma,
// pero no instala nada (con la versión lista, "Actualizar" o salir de la app intentan correrlo y falla). Para probar
// la instalación de verdad, con instaladores de prueba armados con `tauri build`:
//   FAKE_ACTUALIZACIONES_CLAVE        la clave privada con que se firmaron (sin contraseña)
//   FAKE_ACTUALIZACIONES_INSTALADOR   el instalador de la versión más alta; su firma es el `.sig` de al lado
//   FAKE_ACTUALIZACIONES_FIRMADA      la versión para la que se firma el instalador de mentira, si es otra que la que se
//                                     anuncia: la app la tiene que rechazar (`requireSignedVersion`)
//   FAKE_ACTUALIZACIONES_VERSION      la versión que anuncia (si no, la de tauri.conf.json con el último número + 1)
// y `--sin-app`, para abrir solo el servidor.
//
// Atajo para probar, con la app abierta:
//   POST /__pruebas/caido   prende o apaga: `latest.json` responde 503
import { spawn, spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

export const FAKE_UPDATES_PORT = Number(process.env.FAKE_ACTUALIZACIONES_PORT ?? 4012)

/** La versión que sigue a la de `tauri.conf.json`: la app la ve como nueva. */
export function nextVersion(version) {
  const [major, minor, patch] = version.split('.').map(Number)
  return `${major}.${minor}.${patch + 1}`
}

/**
 * Arma un servidor de versiones falso que anuncia `version`, con el instalador y su firma. El script lo abre en el
 * puerto; los tests, en uno cualquiera.
 */
export function createFakeUpdates({ version, installer, signature }) {
  let down = false

  return createServer((req, res) => {
    const path = new URL(req.url ?? '/', 'http://127.0.0.1').pathname
    if (req.method === 'POST' && path === '/__pruebas/caido') {
      down = !down
      return res.end(down ? 'caído' : 'andando')
    }
    if (req.method === 'GET' && path === '/latest.json') {
      if (down) {
        res.statusCode = 503
        return res.end()
      }
      // Como el `latest.json` que arma `tauri build`, para Windows de 64 bits.
      const manifest = {
        version,
        notes: 'Versión de prueba',
        pub_date: new Date().toISOString(),
        platforms: { 'windows-x86_64': { signature, url: `http://${req.headers.host}/instalador.exe` } }
      }
      res.setHeader('Content-Type', 'application/json; charset=utf-8')
      return res.end(JSON.stringify(manifest))
    }
    if (req.method === 'GET' && path === '/instalador.exe') {
      res.setHeader('Content-Type', 'application/octet-stream')
      res.setHeader('Content-Length', installer.length)
      return res.end(installer)
    }
    res.statusCode = 404
    res.end()
  })
}

/** Corre la CLI de Tauri, sin shell: así la contraseña vacía llega como tal. */
function tauri(args) {
  const cli = fileURLToPath(new URL('../node_modules/@tauri-apps/cli/tauri.js', import.meta.url))
  const result = spawnSync(process.execPath, [cli, ...args], { encoding: 'utf8' })
  if (result.status !== 0) throw new Error(`tauri ${args[0]} ${args[1]} falló: ${result.stderr}`)
}

/** La clave, el instalador y su firma que va a servir. Ver las variables al principio. */
function prepare(env) {
  const conf = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
  const version = env.FAKE_ACTUALIZACIONES_VERSION ?? nextVersion(conf.version)
  const dir = mkdtempSync(join(tmpdir(), 'colmena-actualizaciones-'))
  let key = env.FAKE_ACTUALIZACIONES_CLAVE
  if (!key) {
    key = join(dir, 'clave.key')
    tauri(['signer', 'generate', '-w', key, '--ci', '-p', ''])
  }
  let installer = env.FAKE_ACTUALIZACIONES_INSTALADOR
  if (!installer) {
    installer = join(dir, 'instalador.exe')
    writeFileSync(installer, `Instalador de mentira de Colmena (Rust) ${version}\n`)
    tauri(['signer', 'sign', '-f', key, '-p', '', '--app-version', env.FAKE_ACTUALIZACIONES_FIRMADA ?? version, installer])
  }
  return {
    version,
    pubkey: readFileSync(`${key}.pub`, 'utf8').trim(),
    installer: readFileSync(installer),
    signature: readFileSync(`${installer}.sig`, 'utf8').trim()
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const release = prepare(process.env)
  const server = createFakeUpdates(release)
  server.listen(FAKE_UPDATES_PORT, '127.0.0.1', () => {
    console.log(`Servidor de versiones falso en http://127.0.0.1:${FAKE_UPDATES_PORT}, con la versión ${release.version}`)
  })
  if (!process.argv.includes('--sin-app')) {
    const app = spawn(process.execPath, [fileURLToPath(new URL('./dev-rust.mjs', import.meta.url))], {
      stdio: 'inherit',
      env: {
        ...process.env,
        COLMENA_ACTUALIZACIONES: `http://127.0.0.1:${FAKE_UPDATES_PORT}/latest.json`,
        COLMENA_ACTUALIZACIONES_CLAVE: release.pubkey
      }
    })
    app.on('exit', (code) => {
      server.close()
      process.exit(code ?? 0)
    })
  }
}
