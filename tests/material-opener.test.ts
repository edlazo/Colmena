import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { BrakeError } from '../src/core/brake/brake'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { MielStore } from '../src/core/db/miel-store'
import type { MaterialFiles } from '../src/core/material/downloader'
import { MaterialService } from '../src/core/material/material-service'
import { MaterialOpener, type Desktop } from '../src/core/material/opener'
import type { Comision, ElementoMaterial } from '../src/core/miel/pages'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

const files: MaterialFiles = {
  write: async () => {},
  list: async () => new Map(),
  remove: async () => {},
  path: (comisionId, name) => (name === undefined ? `C:/material/${comisionId}` : `C:/material/${comisionId}/${name}`)
}

const comision: Comision = { id: '1001', nombre: 'Álgebra', codigo: '2001', comision: '01', rol: 'Alumno/a', sinLeer: { mensajes: 0, foro: 0 } }

const archivo = (id: string, nombre: string): ElementoMaterial => ({
  id,
  tipo: 'archivo',
  nombre: `Archivo ${id}`,
  descripcion: null,
  lectura: 'Obligatoria',
  subida: '2026-08-10',
  bytes: 1024,
  url: `/contenido/event/descargarElemento/comision/1001/a/${nombre}/id/${id}`,
  archivo: nombre
})

const link = (id: string, tipo: 'link' | 'video', url: string): ElementoMaterial => ({
  ...archivo(id, 'x'),
  tipo,
  url,
  bytes: null,
  archivo: null
})

let db: AppDatabase
let opener: MaterialOpener
let did: string[]
/** Qué pasa cuando se pide bajar un archivo: se baja, falla o salta el freno. */
let download: (id: string) => Promise<void>
let openPathError: string

const bajar = (id: string) => db.write((tx) => tx.run("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id = ?", [id]))
const sinVer = (id: string) =>
  new MaterialService(db).get('1001')?.carpetas[0]?.secciones[0]?.elementos.find((e) => e.id === id)?.sinVer

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  const store = new MielStore(db)
  await store.saveComisiones([comision])
  await store.saveMaterial('1001', [
    {
      nombre: 'Unidad 1',
      descripcion: null,
      secciones: [
        {
          nombre: 'Clase 1',
          descripcion: null,
          elementos: [
            archivo('1', 'guia.pdf'),
            archivo('2', 'esquema.png'),
            archivo('3', 'apunte.docx'),
            archivo('4', 'instalador.exe'),
            link('5', 'link', 'https://example.com/simulador'),
            link('6', 'video', 'https://www.youtube.com/watch?v=prueba'),
            link('7', 'link', 'javascript:alert(1)')
          ]
        }
      ]
    }
  ])
  did = []
  openPathError = ''
  download = (id) => bajar(id)
  const desktop: Desktop = {
    openPath: async (path) => (did.push(`abrir ${path}`), openPathError),
    openExternal: async (url) => void did.push(`navegador ${url}`),
    showItemInFolder: (path) => void did.push(`carpeta ${path}`)
  }
  opener = new MaterialOpener({
    db,
    files,
    desktop,
    downloadNow: async (_comisionId, id) => (did.push(`bajar ${id}`), download(id)),
    markOpened: async (_comisionId, id) => void did.push(`avisar a MIeL ${id}`)
  })
})

describe('abrir un archivo', () => {
  it('un PDF o una imagen bajados van al visor, sin volver a bajarlos, y dejan de estar sin ver', async () => {
    await bajar('1')

    expect(await opener.open('1001', '1')).toEqual({ en: 'visor', url: 'colmena-material://archivo/1001/1' })
    expect(did).toEqual([])
    expect(sinVer('1')).toBe(false)
    expect(sinVer('2')).toBe(true)
  })

  it('uno sin bajar se baja en el momento y después se abre', async () => {
    expect(await opener.open('1001', '2')).toEqual({ en: 'visor', url: 'colmena-material://archivo/1001/2' })
    expect(did).toEqual(['bajar 2'])
  })

  it('si no se pudo bajar, dice por qué y sigue sin ver', async () => {
    download = (id) => db.write((tx) => tx.run("UPDATE material SET intentos = 1, fallo = 'MIeL respondió 404 al bajar el archivo' WHERE id = ?", [id]))
    expect(await opener.open('1001', '1')).toEqual({ en: 'error', motivo: 'MIeL respondió 404 al bajar el archivo' })

    download = async () => {
      throw new BrakeError('Freno de emergencia activado: Lo detuviste con "Detener todo".')
    }
    expect(await opener.open('1001', '1')).toEqual({ en: 'error', motivo: 'Freno de emergencia activado: Lo detuviste con "Detener todo".' })
    expect(sinVer('1')).toBe(true)
  })

  it('un documento se abre con su programa de Windows, desde la carpeta de la materia', async () => {
    await bajar('3')

    expect(await opener.open('1001', '3')).toEqual({ en: 'afuera' })
    expect(did).toEqual(['abrir C:/material/1001/3-apunte.docx'])

    openPathError = 'No hay ningún programa asociado'
    expect(await opener.open('1001', '3')).toEqual({ en: 'error', motivo: 'No hay ningún programa asociado' })
  })

  it('un programa no se ejecuta: se muestra en su carpeta', async () => {
    await bajar('4')

    expect(await opener.open('1001', '4')).toEqual({ en: 'afuera' })
    await opener.openOutside('1001', '4')
    expect(did).toEqual(['carpeta C:/material/1001/4-instalador.exe', 'carpeta C:/material/1001/4-instalador.exe'])
  })

  it('lo que ya no está en MIeL no se abre', async () => {
    expect(await opener.open('1001', '99')).toEqual({ en: 'error', motivo: 'Ese material ya no está en MIeL.' })
  })
})

describe('abrir un link o un video', () => {
  it('se abre en el navegador, se avisa a MIeL como hace su página y deja de estar sin ver', async () => {
    expect(await opener.open('1001', '5')).toEqual({ en: 'afuera' })
    expect(await opener.open('1001', '6')).toEqual({ en: 'afuera' })

    expect(did).toEqual([
      'navegador https://example.com/simulador',
      'avisar a MIeL 5',
      'navegador https://www.youtube.com/watch?v=prueba',
      'avisar a MIeL 6'
    ])
    expect(sinVer('5')).toBe(false)
  })

  it('una dirección que no es http o https no se abre', async () => {
    expect(await opener.open('1001', '7')).toEqual({ en: 'error', motivo: 'La dirección no es una página web.' })
    expect(did).toEqual([])
  })
})

describe('desde el visor y el espacio por materia', () => {
  it('"Abrir con Windows" y "Mostrar en la carpeta" solo con archivos ya bajados', async () => {
    await expect(opener.openOutside('1001', '1')).rejects.toThrow('Ese archivo todavía no se bajó.')
    expect(() => opener.showInFolder('1001', '5')).toThrow('Ese archivo todavía no se bajó.')

    await bajar('1')
    await opener.openOutside('1001', '1')
    opener.showInFolder('1001', '1')
    expect(did).toEqual(['abrir C:/material/1001/1-guia.pdf', 'carpeta C:/material/1001/1-guia.pdf'])
  })

  it('"Mostrar la carpeta" abre la de la materia, o avisa si todavía no hay nada', async () => {
    await opener.showFolder('1001')
    expect(did).toEqual(['abrir C:/material/1001'])

    openPathError = 'No existe'
    await expect(opener.showFolder('1001')).rejects.toThrow('Todavía no se bajó nada de esta materia.')
  })

  it('el visor solo recibe PDF e imágenes ya bajados', async () => {
    await bajar('1')
    await bajar('3')

    expect(opener.viewerPath('1001', '1')).toBe('C:/material/1001/1-guia.pdf')
    expect(opener.viewerPath('1001', '2')).toBeNull()
    expect(opener.viewerPath('1001', '3')).toBeNull()
    expect(opener.viewerPath('1001', '5')).toBeNull()
    expect(opener.viewerPath('1001', '99')).toBeNull()
  })
})
