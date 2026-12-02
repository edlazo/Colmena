import { execFile, spawn } from 'node:child_process'
import { existsSync, readFileSync, rmSync, statSync } from 'node:fs'
import { join } from 'node:path'

/**
 * La última versión de la app de Electron: instala la Colmena de Rust, que viene adentro, y de ahí en más es solo una
 * puerta que la abre. No abre la base, no le pide nada a MIeL y no toca sus datos: los copia Rust.
 *
 * Solo lo es una versión armada con el instalador adentro (`npm run publicar -- --relevo`): sin él, la app es la de siempre.
 * Así se puede volver atrás publicando una versión común, que le llega a quien todavía abre esta: al que ya se mudó no
 * le quedan el inicio con Windows ni los accesos que la abrían.
 */
export interface Handover {
  installer: string
  /** El nombre de la Colmena de Rust y su ejecutable: dicen dónde queda instalada. */
  product: string
  exe: string
  /** Su identificador: dice dónde avisa que abrió. */
  id: string
}

/** Cómo se llaman los accesos directos de esta app desde esta versión: "Colmena" pasa a ser la de Rust. */
export const OLD_SHORTCUT = 'Colmena (anterior).lnk'

const RUN_KEY = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
const APPROVED_KEY = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run'
/** El nombre con el que el instalador anota el inicio con Windows (build/installer.nsh). */
const RUN_NAME = 'ar.colmena.notificador'

/** El instalador de Rust que trae esta versión; `null` si es una versión común. */
export function readHandover(resources: string): Handover | null {
  try {
    const { product, exe, id } = JSON.parse(readFileSync(join(resources, 'relevo', 'relevo.json'), 'utf8')) as Partial<Handover>
    const installer = join(resources, 'relevo', 'Colmena-setup.exe')
    // Van en una ruta y en la línea de comandos del instalador.
    const plain = (name: unknown): name is string => typeof name === 'string' && /^[\w() .-]+$/.test(name)
    return plain(product) && plain(exe) && plain(id) && existsSync(installer) ? { installer, product, exe, id } : null
  } catch {
    return null
  }
}

/**
 * Cómo salió abrir la Colmena de Rust. `notYet`: no falló, pero todavía no abrió (la persona no contestó la mudanza, o la
 * dejó para otro momento).
 */
export type Launch = 'opened' | 'failed' | 'notYet'

export interface HandoverDeps {
  /** El ejecutable de Rust, si ya está instalado. */
  installedExe(): string | null
  /** Cómo tenía la persona esta app: se respeta en la de Rust. */
  startsWithWindows(): Promise<boolean>
  hasDesktopShortcut(): boolean
  /** Una sola a la vez instala. */
  lock(): boolean
  unlock(): void
  install(args: string[]): Promise<boolean>
  /** Abre la Colmena de Rust y espera a que termine de abrir. */
  launch(exe: string, args: string[]): Promise<Launch>
  /** Saca el inicio con Windows y los accesos directos de esta app. */
  retire(): Promise<void>
  /** No se pudo instalar o abrir. Devuelve si se reintenta. */
  askRetry(): Promise<boolean>
  /** Busca una versión nueva de esta app, por si hay que arreglar el cambio. */
  update(): Promise<void>
}

/** Instala la Colmena de Rust si falta, la abre y retira esta. */
export async function handOver(deps: HandoverDeps, hidden: boolean): Promise<void> {
  let retrying = false
  do {
    // Que el ejecutable esté no dice que sirva (una instalación cortada a la mitad lo deja): al reintentar, se reinstala.
    const exe = await ensureInstalled(deps, retrying)
    // Otra copia de esta app la está instalando: ella la abre.
    if (exe === 'busy') return
    const launch = exe === null ? 'failed' : await deps.launch(exe, hidden ? ['--oculta'] : [])
    // Recién con la de Rust abierta: si no, la persona conserva por dónde entrar y la puerta prueba la próxima vez.
    if (launch === 'opened') await deps.retire()
    if (launch !== 'failed') return deps.update()
    retrying = true
  } while (await deps.askRetry())
  return deps.update()
}

async function ensureInstalled(deps: HandoverDeps, reinstall: boolean): Promise<string | 'busy' | null> {
  const installed = reinstall ? null : deps.installedExe()
  if (installed !== null) return installed
  if (!deps.lock()) return 'busy'
  try {
    const args = ['/S']
    if (await deps.startsWithWindows()) args.push('/INICIO')
    if (!deps.hasDesktopShortcut()) args.push('/NOESCRITORIO')
    return (await deps.install(args)) ? deps.installedExe() : null
  } finally {
    // La de Rust no se abre mientras esta tenga tomado el candado de la carpeta de datos.
    deps.unlock()
  }
}

/** Dónde se instala: siempre ahí, así se la encuentra sin leer el registro. */
export const installDir = (localAppData: string, handover: Handover): string => join(localAppData, handover.product)

/** El archivo que la Colmena de Rust deja al terminar de abrir (src-tauri/src/apertura.rs). */
export const openedFile = (localAppData: string, handover: Handover): string => join(localAppData, handover.id, 'abierta.txt')

/**
 * Corre el instalador de Rust en silencio. `/D=` va último y sin comillas aunque la ruta tenga espacios (lo pide NSIS):
 * por eso la línea de comandos se arma a mano.
 */
export function runInstaller(handover: Handover, args: string[], dir: string): Promise<boolean> {
  return new Promise<boolean>((resolve) => {
    const child = spawn(handover.installer, [...args, `/D=${dir}`], { argv0: `"${handover.installer}"`, windowsVerbatimArguments: true, stdio: 'ignore' })
    child.on('error', () => resolve(false))
    child.on('exit', (code) => resolve(code === 0))
  }).catch(cannotRun)
}

/** Con qué código sale la Colmena de Rust si la persona deja la mudanza para otro momento (`SIN_ABRIR`). */
export const NOT_NOW = 3

/** Lo más que se espera a que termine de abrir: la mudanza puede estar preguntándole algo a la persona. */
const OPEN_LIMIT_MS = 10 * 60_000
const LOOK_EVERY_MS = 250

/**
 * Abre la Colmena de Rust, que sigue aunque esta se cierre, y espera a que avise en `opened` que terminó de abrir: que el
 * proceso empiece, o que pase un rato sin fallar, no lo dice.
 */
export function launchExe(exe: string, args: string[], opened: string, limitMs = OPEN_LIMIT_MS): Promise<Launch> {
  const since = Date.now()
  // Salió bien sin avisar: ya había otra abierta, y vale el aviso de esa.
  let another = false
  return new Promise<Launch>((resolve) => {
    const child = spawn(exe, args, { detached: true, stdio: 'ignore' })
    child.unref()
    const finish = (launch: Launch) => {
      clearInterval(looking)
      clearTimeout(limit)
      resolve(launch)
    }
    const looking = setInterval(() => {
      const at = modifiedAt(opened)
      if (at !== null && (another || at >= since)) finish('opened')
    }, LOOK_EVERY_MS)
    const limit = setTimeout(() => finish('notYet'), limitMs)
    child.on('error', () => finish('failed'))
    child.on('exit', (code) => {
      if (code === 0) another = true
      else finish(code === NOT_NOW ? 'notYet' : 'failed')
    })
  }).catch((err: unknown) => {
    cannotRun(err)
    return 'failed'
  })
}

function modifiedAt(path: string): number | null {
  try {
    return statSync(path).mtimeMs
  } catch {
    return null
  }
}

/** Según por qué Windows no lo deja correr (dañado, bloqueado), `spawn` avisa con 'error' o tira. */
function cannotRun(err: unknown): boolean {
  console.error('No se pudo correr un programa', err)
  return false
}

/** Lo que se usa de `autoUpdater` (electron-updater). */
export interface Updater {
  autoInstallOnAppQuit: boolean
  on(event: 'update-not-available' | 'update-downloaded' | 'error', listener: () => void): unknown
  checkForUpdates(): Promise<unknown>
}

/** Lo más que espera la puerta a que se busque y se baje una versión nueva de esta app. */
const UPDATE_LIMIT_MS = 10 * 60_000

/** Busca una versión nueva y, si hay, espera a que baje. Nunca falla: sin red, la puerta cumple igual. */
export function waitForUpdate(updater: Updater): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, UPDATE_LIMIT_MS)
    updater.autoInstallOnAppQuit = true
    for (const event of ['update-not-available', 'update-downloaded', 'error'] as const) updater.on(event, () => resolve())
    updater.checkForUpdates().then(
      (result) => {
        if (!result) resolve()
      },
      () => resolve()
    )
  })
}

type Reg = (args: string[]) => Promise<string | null>

/** `reg.exe`: lo que muestra, o `null` si falla (por ejemplo, el valor no está). */
const reg: Reg = (args) => new Promise((resolve) => execFile('reg.exe', args, { windowsHide: true }, (err, out) => resolve(err ? null : out)))

/** Si arranca con Windows, y no se desactivó en el Administrador de tareas. */
export async function startsWithWindows(run: Reg = reg): Promise<boolean> {
  if ((await run(['query', RUN_KEY, '/v', RUN_NAME])) === null) return false
  const approved = await run(['query', APPROVED_KEY, '/v', RUN_NAME])
  // El primer byte es impar si está desactivado.
  const first = /REG_BINARY\s+([0-9A-Fa-f]{2})/.exec(approved ?? '')?.[1]
  return first === undefined || parseInt(first, 16) % 2 === 0
}

/** Saca el inicio con Windows y los accesos directos de esta app. Lo que no se puede sacar no frena nada. */
export async function retire(folders: string[], run: Reg = reg): Promise<void> {
  for (const key of [RUN_KEY, APPROVED_KEY]) await run(['delete', key, '/v', RUN_NAME, '/f'])
  for (const folder of folders) {
    try {
      rmSync(join(folder, OLD_SHORTCUT), { force: true })
    } catch (err) {
      console.error('No se pudo sacar un acceso directo', err)
    }
  }
}
