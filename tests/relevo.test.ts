import { mkdirSync, mkdtempSync, existsSync, readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { handOver, installDir, launchExe, NOT_NOW, OLD_SHORTCUT, openedFile, readHandover, retire, runInstaller, startsWithWindows, waitForUpdate, type HandoverDeps, type Updater } from '../src/main/relevo'

let dir: string

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'colmena-relevo-'))
})

afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
})

/** Una PC de mentira: anota en orden lo que hace la puerta. */
function pc(changes: { installed?: boolean; startup?: boolean; desktop?: boolean; locked?: boolean; installFails?: number; launchFails?: number; notYet?: boolean; retries?: number } = {}) {
  const done: string[] = []
  const state = { installed: changes.installed ?? false, installFails: changes.installFails ?? 0, launchFails: changes.launchFails ?? 0, retries: changes.retries ?? 0 }
  const deps: HandoverDeps = {
    installedExe: () => (state.installed ? 'colmena-rust.exe' : null),
    startsWithWindows: async () => changes.startup ?? true,
    hasDesktopShortcut: () => changes.desktop ?? true,
    lock: () => !changes.locked,
    unlock: () => void done.push('suelta'),
    install: async (args) => {
      done.push(`instala ${args.join(' ')}`)
      if (state.installFails-- > 0) return false
      state.installed = true
      return true
    },
    launch: async (exe, args) => {
      done.push(['abre', exe, ...args].join(' '))
      if (changes.notYet) return 'notYet'
      return state.launchFails-- <= 0 ? 'opened' : 'failed'
    },
    retire: async () => void done.push('retira'),
    askRetry: async () => {
      done.push('pregunta')
      return state.retries-- > 0
    },
    update: async () => void done.push('busca versión')
  }
  return { deps, done }
}

describe('el relevo', () => {
  it('instala la Colmena de Rust como la persona tenía esta, la abre y recién después se retira', async () => {
    const p = pc()
    await handOver(p.deps, false)
    expect(p.done).toEqual(['instala /S /INICIO', 'suelta', 'abre colmena-rust.exe', 'retira', 'busca versión'])
  })

  it('sin inicio con Windows ni acceso en el escritorio, no los agrega', async () => {
    const p = pc({ startup: false, desktop: false })
    await handOver(p.deps, false)
    expect(p.done[0]).toBe('instala /S /NOESCRITORIO')
  })

  it('ya instalada, es solo una puerta: la abre sin tomar el candado, también oculta', async () => {
    const p = pc({ installed: true })
    await handOver(p.deps, true)
    expect(p.done).toEqual(['abre colmena-rust.exe --oculta', 'retira', 'busca versión'])
  })

  it('si otra copia la está instalando, no hace nada', async () => {
    const p = pc({ locked: true })
    await handOver(p.deps, false)
    expect(p.done).toEqual([])
  })

  it('si no se puede instalar no se retira nada, suelta el candado y busca una versión que lo arregle', async () => {
    const p = pc({ installFails: 9 })
    await handOver(p.deps, false)
    expect(p.done).toEqual(['instala /S /INICIO', 'suelta', 'pregunta', 'busca versión'])
  })

  it('si está pero no se puede abrir tampoco se retira, y al reintentar la instala de nuevo', async () => {
    const p = pc({ installed: true, launchFails: 1, retries: 1 })
    await handOver(p.deps, false)
    expect(p.done).toEqual(['abre colmena-rust.exe', 'pregunta', 'instala /S /INICIO', 'suelta', 'abre colmena-rust.exe', 'retira', 'busca versión'])
  })

  it('si la de Rust se cerró sin abrir, o todavía no abrió, no se retira nada ni se pregunta', async () => {
    const p = pc({ notYet: true })
    await handOver(p.deps, false)
    expect(p.done).toEqual(['instala /S /INICIO', 'suelta', 'abre colmena-rust.exe', 'busca versión'])
  })

  it('si el instalador falla después de dejar el ejecutable, al reintentar lo corre de nuevo', async () => {
    const p = pc({ installFails: 1, retries: 1 })
    const { install } = p.deps
    let installed = false
    p.deps.installedExe = () => (installed ? 'colmena-rust.exe' : null)
    p.deps.install = async (args) => {
      installed = true
      return install(args)
    }
    await handOver(p.deps, false)
    expect(p.done).toEqual(['instala /S /INICIO', 'suelta', 'pregunta', 'instala /S /INICIO', 'suelta', 'abre colmena-rust.exe', 'retira', 'busca versión'])
  })
})

describe('abrir la Colmena de Rust', () => {
  const opened = () => join(dir, 'abierta.txt')
  /** `avisa`: escribe el aviso, como la de Rust al terminar de abrir. */
  const launch = (code: string, limitMs = 10_000) =>
    launchExe(process.execPath, ['-e', `const avisa = () => require('fs').writeFileSync(${JSON.stringify(opened())}, ''); ${code}`], opened(), limitMs)
  /** El aviso de una vez anterior. */
  const before = () => {
    writeFileSync(opened(), '')
    utimesSync(opened(), new Date(2026, 0, 1), new Date(2026, 0, 1))
  }

  it('se abrió recién cuando avisa, aunque antes le haya preguntado algo a la persona', async () => {
    const started = Date.now()
    expect(await launch('setTimeout(avisa, 800); setTimeout(() => {}, 3000)')).toBe('opened')
    expect(Date.now() - started).toBeGreaterThanOrEqual(800)
  })

  it('si sigue corriendo sin avisar, todavía no abrió: no alcanza con el tiempo ni con el aviso de otra vez', async () => {
    before()
    expect(await launch('setTimeout(() => {}, 1500)', 700)).toBe('notYet')
  })

  it('si salió porque ya había otra, vale el aviso de esa', async () => {
    before()
    expect(await launch('')).toBe('opened')
  })

  it('si la otra todavía no terminó de abrir, se la espera', async () => {
    expect(await launch('', 700)).toBe('notYet')
    const waiting = launch('')
    setTimeout(() => writeFileSync(opened(), ''), 700)
    expect(await waiting).toBe('opened')
  })

  it('si la persona deja la mudanza para otro momento no abrió, aunque haya un aviso de antes', async () => {
    before()
    expect(await launch(`process.exit(${NOT_NOW})`)).toBe('notYet')
  })

  it('no se abrió si termina con un error', async () => {
    expect(await launch('process.exit(101)')).toBe('failed')
  })

  it('usa el mismo código y el mismo archivo que la de Rust', () => {
    const apertura = readFileSync('src-tauri/src/apertura.rs', 'utf8')
    expect(apertura).toContain(`pub const SIN_ABRIR: i32 = ${NOT_NOW};`)
    expect(apertura).toContain('const ABIERTA: &str = "abierta.txt";')
    expect(openedFile('C:\\Local', { installer: '', product: 'Colmena', exe: 'colmena-rust.exe', id: 'ar.colmena.escritorio' })).toBe(join('C:\\Local', 'ar.colmena.escritorio', 'abierta.txt'))
  })

  it('un ejecutable que no está, o que Windows no puede correr, no tira: no se abrió, ni se instaló', async () => {
    const broken = join(dir, 'roto.exe')
    writeFileSync(broken, 'no es un programa')

    for (const exe of [broken, join(dir, 'no-esta.exe')]) {
      expect(await launchExe(exe, [], opened()), exe).toBe('failed')
      expect(await runInstaller({ installer: exe, product: 'Colmena', exe: 'colmena-rust.exe', id: 'ar.colmena.escritorio' }, ['/S'], dir), exe).toBe(false)
    }
  })
})

describe('la versión nueva de la puerta', () => {
  beforeEach(() => void vi.useFakeTimers())
  afterEach(() => void vi.useRealTimers())

  /** Un actualizador de mentira, y si la espera ya terminó. */
  async function waiting(check: () => Promise<unknown>) {
    const listeners = new Map<string, () => void>()
    const updater: Updater = { autoInstallOnAppQuit: false, on: (event, listener) => listeners.set(event, listener), checkForUpdates: check }
    let done = false
    void waitForUpdate(updater).then(() => (done = true))
    await vi.advanceTimersByTimeAsync(0)
    return { updater, done: () => done, emit: async (event: string) => (listeners.get(event)!(), await vi.advanceTimersByTimeAsync(0)) }
  }

  it.each(['update-not-available', 'update-downloaded', 'error'])('espera hasta %s, y lo bajado se instala al salir', async (event) => {
    const w = await waiting(async () => ({}))
    expect([w.done(), w.updater.autoInstallOnAppQuit]).toEqual([false, true])
    await w.emit(event)
    expect(w.done()).toBe(true)
  })

  it('no espera si no hay qué buscar o si la búsqueda falla', async () => {
    expect((await waiting(async () => null)).done()).toBe(true)
    expect((await waiting(() => Promise.reject(new Error('sin red')))).done()).toBe(true)
  })

  it('una bajada que no termina se deja a los 10 minutos', async () => {
    const w = await waiting(async () => ({}))
    await vi.advanceTimersByTimeAsync(10 * 60_000 - 1)
    expect(w.done()).toBe(false)
    await vi.advanceTimersByTimeAsync(1)
    expect(w.done()).toBe(true)
  })
})

describe('el instalador que trae la versión', () => {
  const write = (data: unknown, installer = true) => {
    mkdirSync(join(dir, 'relevo'), { recursive: true })
    writeFileSync(join(dir, 'relevo', 'relevo.json'), typeof data === 'string' ? data : JSON.stringify(data))
    if (installer) writeFileSync(join(dir, 'relevo', 'Colmena-setup.exe'), 'MZ')
  }

  it('una versión común no trae ninguno', () => {
    expect(readHandover(dir)).toBeNull()
  })

  it('con el instalador y sus datos, es la del relevo', () => {
    write({ product: 'Colmena', exe: 'colmena-rust.exe', id: 'ar.colmena.escritorio' })
    const handover = readHandover(dir)!
    expect(handover).toEqual({ installer: join(dir, 'relevo', 'Colmena-setup.exe'), product: 'Colmena', exe: 'colmena-rust.exe', id: 'ar.colmena.escritorio' })
    expect(installDir('C:\\Local', handover)).toBe(join('C:\\Local', 'Colmena'))
  })

  it('a medias o con nombres raros, es una versión común', () => {
    write({ product: 'Colmena', exe: 'colmena-rust.exe', id: 'ar.colmena.escritorio' }, false)
    expect(readHandover(dir)).toBeNull()
    for (const data of ['no es json', {}, { product: 'Colmena' }, { product: 'Colmena', exe: 'a.exe' }, { product: '..\\x', exe: 'a.exe', id: 'a' }, { product: 'a" /X', exe: 'a.exe', id: 'a' }, { product: 'Colmena', exe: '', id: 'a' }, { product: 'Colmena', exe: 'a.exe', id: '..\\a' }]) {
      write(data)
      expect(readHandover(dir), JSON.stringify(data)).toBeNull()
    }
  })
})

describe('cómo estaba la app de antes', () => {
  const registry = (run: boolean, approved: string | null) => async (args: string[]) => {
    if (args[1]!.includes('StartupApproved')) return approved === null ? null : `\r\n    ar.colmena.notificador    REG_BINARY    ${approved}\r\n`
    return run ? '    ar.colmena.notificador    REG_SZ    "C:\\x" --oculta' : null
  }

  it('arranca con Windows si está anotada y no se desactivó en el Administrador de tareas', async () => {
    expect(await startsWithWindows(registry(true, null))).toBe(true)
    expect(await startsWithWindows(registry(true, '020000000000000000000000'))).toBe(true)
    expect(await startsWithWindows(registry(true, '030000001122334455667788'))).toBe(false)
    expect(await startsWithWindows(registry(false, '020000000000000000000000'))).toBe(false)
  })

  it('al retirarse saca su inicio con Windows y sus accesos directos, y nada más', async () => {
    writeFileSync(join(dir, OLD_SHORTCUT), '')
    writeFileSync(join(dir, 'Colmena.lnk'), '')
    const calls: string[][] = []
    await retire([dir, join(dir, 'no está')], async (args) => (calls.push(args), null))

    expect(existsSync(join(dir, OLD_SHORTCUT))).toBe(false)
    expect(existsSync(join(dir, 'Colmena.lnk'))).toBe(true)
    expect(calls.map((c) => [c[0], c[3], c[4]])).toEqual([
      ['delete', 'ar.colmena.notificador', '/f'],
      ['delete', 'ar.colmena.notificador', '/f']
    ])
  })
})
