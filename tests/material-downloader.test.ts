import { randomBytes } from 'node:crypto'
import { mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { BrakeError } from '../src/core/brake/brake'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { MielStore } from '../src/core/db/miel-store'
import { MAX_DOWNLOAD_ATTEMPTS, MaterialDownloader, type MaterialFiles } from '../src/core/material/downloader'
import { fileName } from '../src/core/material/names'
import { NotLoggedInError, type CarpetaMaterial, type Comision, type ElementoMaterial } from '../src/core/miel/pages'
import { MielError } from '../src/core/miel/session'
import { DiskMaterialFiles } from '../src/main/material-files'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

class MemoryFiles implements MaterialFiles {
  path = (comisionId: string, name?: string) => (name === undefined ? `/material/${comisionId}` : `/material/${comisionId}/${name}`)
  saved = new Map<string, Map<string, Uint8Array>>()
  write = async (comisionId: string, name: string, bytes: Uint8Array) => {
    const dir = this.saved.get(comisionId) ?? new Map()
    dir.set(name, bytes)
    this.saved.set(comisionId, dir)
  }
  list = async () => new Map([...this.saved].map(([c, dir]) => [c, [...dir.keys()]]))
  remove = async (comisionId: string, name?: string) => {
    if (name === undefined) this.saved.delete(comisionId)
    else this.saved.get(comisionId)?.delete(name)
  }
  names = (comisionId: string) => [...(this.saved.get(comisionId)?.keys() ?? [])]
}

/** MIeL de mentira: devuelve los bytes del archivo pedido o el error que se le cargue. */
class FakeClient {
  asked: { path: string; mode: object }[] = []
  errors = new Map<string, Error[]>()
  download = async (path: string, _signal?: AbortSignal, mode: object = {}) => {
    this.asked.push({ path, mode })
    const error = this.errors.get(path)?.shift()
    if (error) throw error
    return new TextEncoder().encode(`contenido de ${path}`)
  }
}

const comision = (id: string, codigo: string): Comision => ({
  id,
  nombre: `Materia ${id}`,
  codigo,
  comision: '01-1300',
  rol: 'Alumno/a',
  sinLeer: { mensajes: 0, foro: 0 }
})

const url = (id: string) => `/contenido/event/descargarElemento/comision/1/a/a${id}.pdf/id/${id}`

const archivo = (id: string, cambios: Partial<ElementoMaterial> = {}): ElementoMaterial => ({
  id,
  tipo: 'archivo',
  nombre: `Archivo ${id}`,
  descripcion: null,
  lectura: 'Obligatoria',
  subida: '2026-08-10',
  bytes: 1024,
  url: url(id),
  archivo: `a${id}.pdf`,
  ...cambios
})

const link: ElementoMaterial = { ...archivo('9'), tipo: 'link', url: 'https://example.com', bytes: null, archivo: null }

const materia = (...elementos: ElementoMaterial[]): CarpetaMaterial[] => [
  { nombre: 'Unidad 1', descripcion: null, secciones: [{ nombre: 'Clase 1', descripcion: null, elementos }] }
]

let db: AppDatabase
let store: MielStore
let client: FakeClient
let files: MemoryFiles
let downloader: MaterialDownloader
let sessionRecoveries: number
const signal = new AbortController().signal

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  store = new MielStore(db)
  client = new FakeClient()
  files = new MemoryFiles()
  sessionRecoveries = 0
  downloader = new MaterialDownloader({
    db,
    client,
    files,
    ensureSession: async () => (sessionRecoveries++, true),
    now: () => new Date('2026-10-28T12:00:00.000Z')
  })
  // Tutorías no es de la carrera: queda sin seguir.
  await store.saveComisiones([comision('1001', '2001'), comision('1002', '2002'), comision('9001', 'TUTO')])
  await store.saveMaterial('1001', materia(archivo('1'), link, archivo('2')))
  await store.saveMaterial('1002', materia(archivo('3')))
  await store.saveMaterial('9001', materia(archivo('4')))
})

const ids = (list: { comisionId: string; id: string }[]) => list.map((f) => `${f.comisionId}/${f.id}`)

/** Baja todo lo de la primera bajada y la da por terminada. */
async function firstDone() {
  for (const file of downloader.pending(true, 100)) await downloader.download(file, signal)
  return downloader.finishFirst()
}

describe('qué se baja', () => {
  it('la primera bajada trae los archivos de las materias seguidas, sin links ni videos, en el orden de MIeL', () => {
    const pending = downloader.pending(true, 100)

    expect(ids(pending)).toEqual(['1001/1', '1001/2', '1002/3'])
    expect(pending.every((f) => f.first)).toBe(true)
    expect(downloader.pending(false, 100)).toEqual([])
  })

  it('no se baja nada de una materia cuya lista todavía no se leyó, por ejemplo al volver a seguirla', async () => {
    await db.write((tx) => tx.run("UPDATE comisiones SET material_leido_el = NULL WHERE id = '1002'"))

    expect(ids(downloader.pending(true, 100))).toEqual(['1001/1', '1001/2'])
  })

  it('cada archivo bajado queda con el número y su nombre, y se pide marcado como primera bajada', async () => {
    const [file] = downloader.pending(true, 1)

    expect(await downloader.download(file!, signal)).toBe(true)
    expect(client.asked).toEqual([{ path: url('1'), mode: { firstDownload: true } }])
    expect(files.names('1001')).toEqual(['1-a1.pdf'])
    expect(ids(downloader.pending(true, 100))).toEqual(['1001/2', '1002/3'])
  })

  it('al terminar la primera bajada de una materia avisa una sola vez, y después baja lo nuevo y lo que cambió', async () => {
    expect(await firstDone()).toEqual(['1001', '1002'])
    expect(await downloader.finishFirst()).toEqual([])

    await store.saveMaterial('1001', materia(archivo('1', { subida: '2026-10-01' }), link, archivo('2'), archivo('5')))
    const pending = downloader.pending(false, 100)

    expect(ids(pending)).toEqual(['1001/1', '1001/5'])
    expect(pending.every((f) => !f.first)).toBe(true)
    await downloader.download(pending[0]!, signal)
    expect(client.asked.at(-1)).toEqual({ path: url('1'), mode: {} })
  })
})

describe('fallos', () => {
  it('un archivo que falla queda con el motivo y se reintenta después, hasta el máximo de intentos', async () => {
    client.errors.set(url('1'), Array(1 + MAX_DOWNLOAD_ATTEMPTS).fill(new MielError('unexpected', 'MIeL respondió 404 al bajar el archivo')))

    expect(await firstDone()).toEqual(['1001', '1002'])
    expect(db.get('SELECT intentos, fallo FROM material WHERE id = ?', ['1'])).toEqual({
      intentos: 1,
      fallo: 'MIeL respondió 404 al bajar el archivo'
    })

    for (let i = 1; i < MAX_DOWNLOAD_ATTEMPTS; i++) {
      expect(ids(downloader.pending(false, 100))).toEqual(['1001/1'])
      await downloader.download(downloader.pending(false, 1)[0]!, signal)
    }
    expect(downloader.pending(false, 100)).toEqual([])

    // "Bajar ahora" lo intenta igual, como pedido del usuario.
    const now = downloader.one('1001', '1')
    expect(now).toMatchObject({ first: false })
    expect(await downloader.download(now!, signal, true)).toBe(false)
    expect(client.asked.at(-1)?.mode).toEqual({ manual: true })
  })

  it('si la sesión venció, entra de nuevo y lo baja', async () => {
    client.errors.set(url('1'), [new NotLoggedInError()])

    expect(await downloader.download(downloader.pending(true, 1)[0]!, signal)).toBe(true)
    expect(sessionRecoveries).toBe(1)
  })

  it('el freno no cuenta como intento fallido: corta la bajada', async () => {
    client.errors.set(url('1'), [new BrakeError('Freno de emergencia activado')])

    await expect(downloader.download(downloader.pending(true, 1)[0]!, signal)).rejects.toBeInstanceOf(BrakeError)
    expect(db.get('SELECT intentos FROM material WHERE id = ?', ['1'])).toEqual({ intentos: 0 })
  })

  it('sin conexión, o si la sesión no se pudo recuperar, no gasta intentos', async () => {
    client.errors.set(url('1'), [new MielError('network', 'No se pudo conectar con MIeL')])
    await expect(downloader.download(downloader.pending(true, 1)[0]!, signal)).rejects.toBeInstanceOf(MielError)

    client.errors.set(url('1'), [new NotLoggedInError(), new NotLoggedInError()])
    await expect(downloader.download(downloader.pending(true, 1)[0]!, signal)).rejects.toBeInstanceOf(NotLoggedInError)

    expect(db.get('SELECT intentos FROM material WHERE id = ?', ['1'])).toEqual({ intentos: 0 })
  })

  it('"Bajar ahora" no aplica a un link ni a un archivo que ya está al día', async () => {
    await firstDone()

    expect(downloader.one('1001', '9')).toBeNull()
    expect(downloader.one('1001', '1')).toBeNull()
  })
})

describe('limpieza', () => {
  it('borra lo que ya no está en MIeL y las materias que ya no figuran; conserva las que no se siguen', async () => {
    await firstDone()
    await files.write('9001', fileName('4', 'a4.pdf'), new Uint8Array())

    await store.saveMaterial('1001', materia(archivo('2')))
    await store.saveComisiones([comision('1001', '2001'), comision('9001', 'TUTO')])
    await downloader.cleanup()

    expect([...files.saved.keys()].sort()).toEqual(['1001', '9001'])
    expect(files.names('1001')).toEqual(['2-a2.pdf'])
    expect(files.names('9001')).toEqual(['4-a4.pdf'])
  })

  it('borra lo que quedó a medio escribir si la app se cortó', async () => {
    const root = await mkdtemp(join(tmpdir(), 'colmena-material-'))
    const disk = new DiskMaterialFiles(root)
    await disk.write('1001', '2-a2.pdf', new TextEncoder().encode('entero'))
    await writeFile(join(root, '1001', '1-a1.pdf.part'), 'a medias')

    await new MaterialDownloader({ db, client, files: disk, ensureSession: async () => true }).cleanup()

    expect(await readdir(join(root, '1001'))).toEqual(['2-a2.pdf'])
    await rm(root, { recursive: true, force: true })
  })
})

describe('texto de los PDF', () => {
  const decode = (bytes: Uint8Array) => new TextDecoder().decode(bytes)
  let texts: MemoryFiles
  /** Saca el "texto" del archivo bajado, por su ruta. */
  const fromDisk = async (path: string) => {
    const [, , comisionId, name] = path.split('/')
    return `texto de ${decode(files.saved.get(comisionId!)!.get(name!)!)}`
  }
  const withText = (extract: (path: string) => Promise<string>) =>
    new MaterialDownloader({ db, client, files, ensureSession: async () => true, texts: { files: texts, extract } })

  beforeEach(() => {
    texts = new MemoryFiles()
  })

  it('al bajar un PDF guarda su texto en la carpeta de los textos, y la limpieza lo conserva', async () => {
    const reader = withText(fromDisk)
    for (const file of reader.pending(true, 100)) await reader.download(file, signal)
    await reader.cleanup()

    expect(files.names('1001')).toEqual(['1-a1.pdf', '2-a2.pdf'])
    expect(texts.names('1001')).toEqual(['1-a1.pdf.txt', '2-a2.pdf.txt'])
    expect(decode(texts.saved.get('1001')!.get('1-a1.pdf.txt')!)).toBe(`texto de contenido de ${url('1')}`)
  })

  it('un PDF que no se puede leer queda bajado igual, con el texto vacío y sin el de una versión anterior', async () => {
    await texts.write('1001', '1-a1.pdf.txt', new TextEncoder().encode('versión anterior'))
    const reader = withText(async () => {
      throw new Error('Invalid PDF structure.')
    })

    expect(await reader.download(reader.pending(true, 1)[0]!, signal)).toBe(true)
    expect(decode(texts.saved.get('1001')!.get('1-a1.pdf.txt')!)).toBe('')
  })

  it('si el texto no se puede guardar, el PDF cuenta como bajado igual', async () => {
    texts.write = async () => {
      throw new Error('ENOSPC: no queda espacio')
    }
    const reader = withText(fromDisk)

    expect(await reader.download(reader.pending(true, 1)[0]!, signal)).toBe(true)
    expect(db.get("SELECT intentos, fallo FROM material WHERE id = '1'")).toEqual({ intentos: 0, fallo: null })
  })

  it('saca el texto de los PDF que ya estaban bajados y no lo tienen, una sola vez', async () => {
    const before = withText(fromDisk)
    for (const file of before.pending(true, 100)) await before.download(file, signal)
    texts.saved.clear()
    const extracted: string[] = []
    const reader = withText(async (path) => (extracted.push(path), fromDisk(path)))

    await reader.fillTexts(signal)
    await reader.fillTexts(signal)

    expect(texts.names('1001')).toEqual(['1-a1.pdf.txt', '2-a2.pdf.txt'])
    expect(extracted).toEqual(['/material/1001/1-a1.pdf', '/material/1001/2-a2.pdf', '/material/1002/3-a3.pdf'])
  })

  it('la limpieza borra el texto de lo que ya no está, y cerrar sesión borra todos', async () => {
    const reader = withText(fromDisk)
    for (const file of reader.pending(true, 100)) await reader.download(file, signal)
    await texts.write('1001', '7-ya-no-esta.pdf.txt', new Uint8Array())
    await texts.write('5555', '1-de-otra.pdf.txt', new Uint8Array())

    await reader.cleanup()
    expect([...(await texts.list()).keys()]).toEqual(['1001', '1002'])
    expect(texts.names('1001')).toEqual(['1-a1.pdf.txt', '2-a2.pdf.txt'])

    await reader.wipeTexts()
    expect(texts.saved.size).toBe(0)
  })
})

describe('fileName', () => {
  it('saca lo que Windows no acepta y conserva la extensión', () => {
    expect(fileName('7', 'guía 1: vectores?.pdf')).toBe('7-guía 1_ vectores_.pdf')
    expect(fileName('7', 'a/b\\c.pdf')).toBe('7-a_b_c.pdf')
    expect(fileName('7', 'termina en punto. ')).toBe('7-termina en punto')
    expect(fileName('7', `${'x'.repeat(200)}.pdf`)).toMatch(/^7-x+\.pdf$/)
    expect(fileName('7', `${'x'.repeat(200)}.pdf`).length).toBe(122)
    expect(fileName('7', null)).toBe('7-archivo')
  })
})

describe('DiskMaterialFiles', () => {
  let root: string

  beforeEach(async () => {
    root = await mkdtemp(join(tmpdir(), 'colmena-material-'))
  })

  afterEach(async () => {
    await rm(root, { recursive: true, force: true })
  })

  it('guarda en una carpeta por comisión, lista lo guardado y borra', async () => {
    const disk = new DiskMaterialFiles(root)
    await disk.write('1001', '1-a.pdf', new TextEncoder().encode('uno'))
    await disk.write('1001', '1-a.pdf', new TextEncoder().encode('otra versión'))
    await disk.write('1002', '3-c.pdf', new Uint8Array())

    expect(await readFile(join(root, '1001', '1-a.pdf'), 'utf8')).toBe('otra versión')
    expect(await readdir(join(root, '1001'))).toEqual(['1-a.pdf'])
    expect(await disk.list()).toEqual(new Map([['1001', ['1-a.pdf']], ['1002', ['3-c.pdf']]]))

    await disk.remove('1001', '1-a.pdf')
    await disk.remove('1002')
    expect(await disk.list()).toEqual(new Map([['1001', []]]))
  })

  it.runIf(process.platform === 'win32')('en Windows, lo guardado queda marcado como venido de internet', async () => {
    await new DiskMaterialFiles(root).write('1001', '1-a.doc', new TextEncoder().encode('uno'))

    expect(await readFile(join(root, '1001', '1-a.doc:Zone.Identifier'), 'utf8')).toBe('[ZoneTransfer]\r\nZoneId=3\r\n')
    expect(await readdir(join(root, '1001'))).toEqual(['1-a.doc'])
  })

  it('sin carpeta todavía, no hay nada', async () => {
    expect(await new DiskMaterialFiles(join(root, 'no-existe')).list()).toEqual(new Map())
  })

  it('no escribe ni borra fuera de su carpeta', async () => {
    const disk = new DiskMaterialFiles(root)

    await expect(disk.write('..', 'x.pdf', new Uint8Array())).rejects.toThrow()
    await expect(disk.write('1001', '../x.pdf', new Uint8Array())).rejects.toThrow()
    await expect(disk.write('1001', '..', new Uint8Array())).rejects.toThrow()
    await expect(disk.remove('1001', '..\\..\\x')).rejects.toThrow()
  })
})
