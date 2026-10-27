import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { MielStore } from '../src/core/db/miel-store'
import { MaterialDownloader, type MaterialFiles } from '../src/core/material/downloader'
import { DAY_BUDGET, MAX_NEW_PER_ROUND, MaterialSync } from '../src/core/material/material-sync'
import type { CarpetaMaterial, Comision, ElementoMaterial } from '../src/core/miel/pages'
import { MielError } from '../src/core/miel/session'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

class MemoryFiles implements MaterialFiles {
  path = (comisionId: string, name?: string) => (name === undefined ? `/material/${comisionId}` : `/material/${comisionId}/${name}`)
  saved = new Map<string, Set<string>>()
  write = async (comisionId: string, name: string) => void this.saved.set(comisionId, (this.saved.get(comisionId) ?? new Set()).add(name))
  list = async () => new Map([...this.saved].map(([c, names]) => [c, [...names]]))
  remove = async (comisionId: string, name?: string) => void (name === undefined ? this.saved.delete(comisionId) : this.saved.get(comisionId)?.delete(name))
}

const comision = (id: string): Comision => ({ id, nombre: `Materia ${id}`, codigo: '2001', comision: '01', rol: 'Alumno/a', sinLeer: { mensajes: 0, foro: 0 } })

const archivo = (id: string): ElementoMaterial => ({
  id,
  tipo: 'archivo',
  nombre: `Archivo ${id}`,
  descripcion: null,
  lectura: 'Obligatoria',
  subida: '2026-08-10',
  bytes: 1024,
  url: `/contenido/event/descargarElemento/comision/1/a/a${id}.pdf/id/${id}`,
  archivo: `a${id}.pdf`
})

const materia = (...ids: string[]): CarpetaMaterial[] => [
  { nombre: 'Unidad 1', descripcion: null, secciones: [{ nombre: 'Clase 1', descripcion: null, elementos: ids.map(archivo) }] }
]

let db: AppDatabase
let store: MielStore
let files: MemoryFiles
let asked: { path: string; mode: object }[]
let failing: Set<string>
let waits: number[]
let roundRunning: boolean
let requestsToday: number
let roundRoom: number
/** Mientras está puesta, la próxima bajada espera a que se cumpla. */
let hold: Promise<void> | null
/** Lo que se veía como "bajando" cada vez que cambió algo. */
let seen: string[]
let sync: MaterialSync
const signal = new AbortController().signal

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  store = new MielStore(db)
  files = new MemoryFiles()
  asked = []
  failing = new Set()
  waits = []
  roundRunning = false
  requestsToday = 0
  roundRoom = 40
  hold = null
  seen = []
  const client = {
    download: async (path: string, _signal?: AbortSignal, mode: object = {}) => {
      asked.push({ path, mode })
      const held = hold
      hold = null
      await held
      if (failing.has(path)) throw new MielError('unexpected', 'MIeL respondió 404 al bajar el archivo')
      return new Uint8Array([1])
    }
  }
  const downloader = new MaterialDownloader({ db, client, files, ensureSession: async () => true })
  sync = new MaterialSync({
    downloader,
    files,
    roundRunning: () => roundRunning,
    requestsToday: () => requestsToday,
    roundRoom: () => roundRoom,
    onChange: () => seen.push(sync.current()?.id ?? '-'),
    wait: async (ms, s) => {
      waits.push(ms)
      // La vuelta termina mientras la bajada la espera.
      if (ms === 2_000) roundRunning = false
      s.throwIfAborted()
    },
    random: () => 0.5
  })
  await store.saveComisiones([comision('1001'), comision('1002')])
  await store.saveMaterial('1001', materia('1', '2'))
  await store.saveMaterial('1002', materia('3'))
})

const pathOf = (id: string) => archivo(id).url

/** Corre la primera bajada hasta que termina. */
const firstDownload = () => sync.afterRound()

describe('primera bajada', () => {
  it('baja todo, de a un archivo y con espera, marcada para el freno; al final cierra la primera bajada', async () => {
    await sync.afterRound()

    expect(asked).toEqual(['1', '2', '3'].map((id) => ({ path: pathOf(id), mode: { firstDownload: true } })))
    expect(waits).toEqual([9000, 9000, 9000])
    expect(seen).toEqual(['1', '-', '2', '-', '3', '-', '-'])
    expect(db.all('SELECT id FROM comisiones WHERE material_bajado_el IS NOT NULL ORDER BY id')).toEqual([{ id: '1001' }, { id: '1002' }])
  })

  it('cada materia avisa que está cargada apenas termina su último archivo', async () => {
    const loaded: string[] = []
    sync = new MaterialSync({
      downloader: new MaterialDownloader({ db, client: { download: async (path) => (asked.push({ path, mode: {} }), new Uint8Array([1])) }, files, ensureSession: async () => true }),
      files,
      roundRunning: () => false,
      requestsToday: () => 0,
      roundRoom: () => 40,
      onLoaded: (ids) => loaded.push(`${ids.join(',')} después de ${asked.length} archivos`),
      wait: async () => {},
      random: () => 0.5
    })

    await sync.afterRound()

    expect(loaded).toEqual(['1001 después de 2 archivos', '1002 después de 3 archivos'])
  })

  it('si hay una vuelta corriendo, la espera antes de seguir', async () => {
    roundRunning = true

    await firstDownload()

    expect(waits.slice(0, 2)).toEqual([2_000, 9000])
    expect(asked).toHaveLength(3)
  })

  it('si se corta, sigue después de la vuelta siguiente', async () => {
    let calls = 0
    const stopping = new AbortController()
    // Corta la bajada cuando sale el primer archivo.
    sync = new MaterialSync({
      downloader: new MaterialDownloader({
        db,
        client: {
          download: async (path, s) => {
            asked.push({ path, mode: {} })
            if (++calls === 1) stopping.abort()
            s?.throwIfAborted()
            return new Uint8Array([1])
          }
        },
        files,
        ensureSession: async () => true
      }),
      files,
      roundRunning: () => false,
      requestsToday: () => 0,
      roundRoom: () => 40,
      wait: async (_ms, s) => s.throwIfAborted(),
      random: () => 0.5
    })
    stopping.signal.addEventListener('abort', () => void sync.stop())

    await sync.afterRound()
    expect(asked.map((a) => a.path)).toEqual([pathOf('1')])

    await sync.afterRound()
    expect(asked.map((a) => a.path)).toEqual([pathOf('1'), pathOf('1'), pathOf('2'), pathOf('3')])
  })
})

describe('lo nuevo, dentro de la vuelta', () => {
  beforeEach(async () => {
    await firstDownload()
    asked = []
    waits = []
    await store.saveMaterial('1001', materia('1', '2', '4', '5', '6', '7', '8', '9', '10'))
  })

  it(`baja como mucho ${MAX_NEW_PER_ROUND} por vuelta, contados para el día`, async () => {
    await sync.downloadNew(signal)

    expect(asked.map((a) => a.path)).toEqual(['4', '5', '6', '7', '8'].map(pathOf))
    expect(asked.every((a) => Object.keys(a.mode).length === 0)).toBe(true)
  })

  it(`no pasa de ${DAY_BUDGET} peticiones en el día`, async () => {
    requestsToday = DAY_BUDGET - 2
    await sync.downloadNew(signal)
    expect(asked).toHaveLength(2)

    requestsToday = DAY_BUDGET + 10
    await sync.downloadNew(signal)
    expect(asked).toHaveLength(2)
  })

  it('no pasa lo que le queda a la vuelta en curso', async () => {
    roundRoom = 2
    await sync.downloadNew(signal)
    expect(asked).toHaveLength(2)

    roundRoom = 0
    await sync.downloadNew(signal)
    expect(asked).toHaveLength(2)
  })

  it('un archivo que falla no frena los demás', async () => {
    failing.add(pathOf('4'))

    await sync.downloadNew(signal)

    expect(asked).toHaveLength(5)
    expect(db.get('SELECT intentos FROM material WHERE id = ?', ['4'])).toEqual({ intentos: 1 })
  })
})

describe('"Bajar ahora" y cerrar sesión', () => {
  it('"Bajar ahora" baja en el momento como pedido del usuario, aunque haya fallado', async () => {
    failing.add(pathOf('2'))
    await firstDownload()
    failing.clear()
    asked = []

    await sync.downloadNow('1001', '2')
    await sync.downloadNow('1001', '1')

    expect(asked).toEqual([{ path: pathOf('2'), mode: { manual: true } }])
  })

  it('"Bajar ahora" sobre el archivo que se está bajando espera su turno y no lo baja otra vez', async () => {
    let release = () => {}
    hold = new Promise((resolve) => (release = resolve))
    const first = firstDownload()
    await vi.waitFor(() => expect(sync.current()).toEqual({ comisionId: '1001', id: '1' }))

    const now = sync.downloadNow('1001', '1')
    release()
    await Promise.all([first, now])

    expect(asked.map((a) => a.path)).toEqual(['1', '2', '3'].map(pathOf))
    expect(seen).toEqual(['1', '-', '2', '-', '3', '-', '-'])
  })

  it('cerrar sesión corta la bajada y borra todo el material de la PC', async () => {
    await firstDownload()

    await sync.wipe()

    expect(files.saved.size).toBe(0)
  })
})
