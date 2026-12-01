// La última versión de la app de Electron, con el instalador de la Colmena de Rust adentro (src/main/relevo.ts).
// `npm run instalador:relevo` la arma; `npm run publicar -- --relevo` la publica.
import { spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { buildReal, realConfig } from './instalador-real.mjs'

const ROOT = fileURLToPath(new URL('..', import.meta.url))

/** Lo que se suma a la configuración de siempre (`build` de package.json) para la versión del relevo. */
export function relevoConfig(build) {
  return {
    ...build,
    extraResources: [{ from: 'build/relevo', to: 'relevo' }],
    // "Colmena" pasa a ser el acceso directo de la de Rust: al actualizarse, el de esta se renombra y después se saca.
    nsis: { ...build.nsis, shortcutName: 'Colmena (anterior)' }
  }
}

/** Lo que la puerta tiene que saber de la de Rust (`readHandover`, en src/main/relevo.ts). */
export function relevoData() {
  const { productName, mainBinaryName, identifier } = realConfig()
  return { product: productName, exe: `${mainBinaryName}.exe`, id: identifier }
}

/** Arma el instalador de Rust y lo deja, con sus datos, donde lo toma electron-builder. */
export async function prepareRelevo() {
  const installer = await buildReal()
  const folder = join(ROOT, 'build', 'relevo')
  rmSync(folder, { recursive: true, force: true })
  mkdirSync(folder, { recursive: true })
  copyFileSync(installer, join(folder, 'Colmena-setup.exe'))
  writeFileSync(join(folder, 'relevo.json'), JSON.stringify(relevoData()))
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  prepareRelevo()
    .then(() => {
      const built = spawnSync('npx electron-builder --win --publish never --config scripts/relevo.config.cjs', { stdio: 'inherit', shell: true, cwd: ROOT })
      if (built.status !== 0) throw new Error('electron-builder falló.')
    })
    .catch((err) => {
      console.error(err instanceof Error ? err.message : err)
      process.exit(1)
    })
}
