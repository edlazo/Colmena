import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { MielStore } from '../src/core/db/miel-store'
import { formatOf, MaterialService } from '../src/core/material/material-service'
import type { CarpetaMaterial, Comision, ElementoMaterial } from '../src/core/miel/pages'
import { readBusqueda } from '../src/main/material-ipc'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

const comision = (id: string, nombre: string, codigo: string): Comision => ({
  id,
  nombre,
  codigo,
  comision: '01-1300',
  rol: 'Alumno/a',
  sinLeer: { mensajes: 0, foro: 0 }
})

const archivo = (id: string, nombre: string, archivo: string, cambios: Partial<ElementoMaterial> = {}): ElementoMaterial => ({
  id,
  tipo: 'archivo',
  nombre,
  descripcion: null,
  lectura: 'Obligatoria',
  subida: '2026-08-10',
  bytes: 2048,
  url: `/contenido/event/descargarElemento/comision/1/a/${archivo}/id/${id}`,
  archivo,
  ...cambios
})

const link = (id: string, nombre: string, tipo: 'link' | 'video' = 'link'): ElementoMaterial => ({
  id,
  tipo,
  nombre,
  descripcion: null,
  lectura: 'Complementaria',
  subida: '2026-09-01',
  bytes: null,
  url: 'https://example.com/a',
  archivo: null
})

const carpeta = (nombre: string, secciones: [string, ElementoMaterial[]][], descripcion: string | null = null): CarpetaMaterial => ({
  nombre,
  descripcion,
  secciones: secciones.map(([seccion, elementos]) => ({ nombre: seccion, descripcion: null, elementos }))
})

let db: AppDatabase
let material: MaterialService

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  material = new MaterialService(db)
  const store = new MielStore(db)
  // Tutorías no es de la carrera: queda sin seguir.
  await store.saveComisiones([comision('1001', 'Álgebra', '2001'), comision('1002', 'Física', '2002'), comision('9001', 'Tutorías', 'TUTO')])
  await store.saveMaterial('1001', [
    carpeta('Unidad 1: Vectores', [
      ['Clase 1', [archivo('1', 'Teoría de vectores', 'vectores.pdf', { descripcion: 'Producto escalar' }), link('2', 'Simulador')]],
      ['Guías', [archivo('3', 'Guía 1', 'guia-1.docx', { lectura: 'Complementaria', subida: '2026-09-15' })]]
    ], 'Primer tema'),
    carpeta('Unidad 2: Matrices', [['Clase 2', [archivo('4', 'Esquema', 'esquema.png'), link('5', 'Clase grabada', 'video')]]])
  ])
  await store.saveMaterial('1002', [carpeta('Programa', [['Programa', [archivo('6', 'Programa de Física', 'programa.pdf')]]])])
  await store.saveMaterial('9001', [carpeta('Tutorías', [['Info', [archivo('7', 'Vectores para tutorías', 'tuto.pdf')]]])])
})

describe('material de una materia', () => {
  it('arma carpetas y secciones en el orden de MIeL, con el formato y el estado de cada elemento', () => {
    const result = material.get('1001')

    expect(result?.leidoEl).not.toBeNull()
    expect(result?.carpetas.map((c) => [c.nombre, c.descripcion, c.secciones.map((s) => [s.nombre, s.elementos.map((e) => e.id)])])).toEqual([
      ['Unidad 1: Vectores', 'Primer tema', [['Clase 1', ['1', '2']], ['Guías', ['3']]]],
      ['Unidad 2: Matrices', null, [['Clase 2', ['4', '5']]]]
    ])
    expect(result?.carpetas[0]?.secciones[0]?.elementos).toEqual([
      {
        id: '1',
        formato: 'pdf',
        nombre: 'Teoría de vectores',
        descripcion: 'Producto escalar',
        lectura: 'Obligatoria',
        subida: '2026-08-10',
        bytes: 2048,
        estado: 'por-bajar',
        motivo: null,
        sinVer: true
      },
      {
        id: '2',
        formato: 'link',
        nombre: 'Simulador',
        descripcion: null,
        lectura: 'Complementaria',
        subida: '2026-09-01',
        bytes: null,
        estado: null,
        motivo: null,
        sinVer: true
      }
    ])
  })

  it('una materia cuya lista todavía no se leyó no tiene carpetas; una que ya no está en MIeL es null', async () => {
    await new MielStore(db).saveComisiones([comision('1003', 'Química', '2003')])

    expect(material.get('1003')).toEqual({ comisionId: '1003', leidoEl: null, carpetas: [] })
    expect(material.get('5555')).toBeNull()
  })

  it('el formato sale de la extensión; un SVG no va al visor', () => {
    expect(formatOf('archivo', 'apunte.PDF')).toBe('pdf')
    expect(formatOf('archivo', 'foto.jpeg')).toBe('imagen')
    expect(formatOf('archivo', 'clase.pptx')).toBe('presentacion')
    expect(formatOf('archivo', 'notas.xlsx')).toBe('planilla')
    expect(formatOf('archivo', 'codigo.zip')).toBe('comprimido')
    expect(formatOf('archivo', 'dibujo.svg')).toBe('otro')
    expect(formatOf('archivo', null)).toBe('otro')
    expect(formatOf('video', null)).toBe('video')
  })
})

describe('búsqueda', () => {
  const ids = async (busqueda: Parameters<MaterialService['search']>[0]) => (await material.search(busqueda)).map((r) => r.id)

  it('busca en nombre, descripción, carpeta y sección, sin acentos ni mayúsculas, solo en las materias seguidas', async () => {
    expect(await ids({ texto: 'VECTORES' })).toEqual(['1', '2', '3'])
    expect(await ids({ texto: 'escalar' })).toEqual(['1'])
    expect(await ids({ texto: 'guias' })).toEqual(['3'])
    expect(await ids({ texto: 'teoria vectores' })).toEqual(['1'])
    expect(await ids({ texto: '' })).toEqual(['1', '2', '3', '4', '5', '6'])
  })

  it('cada resultado dice su materia, su carpeta y su sección', async () => {
    expect(await material.search({ texto: 'programa' })).toEqual([
      expect.objectContaining({ id: '6', comisionId: '1002', materia: 'Física', carpeta: 'Programa', seccion: 'Programa' })
    ])
  })

  it('filtra por formato, lectura, fecha de subida y sin ver', async () => {
    expect(await ids({ texto: '', formatos: ['pdf', 'video'] })).toEqual(['1', '5', '6'])
    expect(await ids({ texto: '', obligatoria: false })).toEqual(['2', '3', '5'])
    expect(await ids({ texto: '', desde: '2026-09-01', hasta: '2026-09-01' })).toEqual(['2', '5'])
    expect(await ids({ texto: '', sinVer: false })).toEqual([])
  })

  it('en los PDF bajados busca también en su texto, que lee del disco una vez por versión', async () => {
    const reads: string[] = []
    // Hay texto de una guía de Word y de un PDF sin bajar: no cuentan.
    const onDisk: Record<string, string> = {
      '1-vectores.pdf.txt': 'El teorema de PITÁGORAS',
      '3-guia-1.docx.txt': 'pitagoras',
      '6-programa.pdf.txt': 'pitagoras'
    }
    material = new MaterialService(db, () => null, async (comisionId, name) => (reads.push(`${comisionId}/${name}`), onDisk[name] ?? null))
    await db.write((tx) => tx.run("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id IN ('1', '3')"))

    expect(await ids({ texto: 'pitagoras' })).toEqual(['1'])
    expect(await ids({ texto: 'teorema vectores' })).toEqual(['1'])
    expect(await ids({ texto: '' })).toHaveLength(6)
    expect(reads).toEqual(['1001/1-vectores.pdf.txt'])

    // Una versión nueva del PDF trae su propio texto.
    onDisk['1-vectores.pdf.txt'] = 'Producto cruz'
    await db.write((tx) => tx.run("UPDATE material SET subida = '2026-10-01', bajado_de = '2026-10-01|2048' WHERE id = '1'"))
    expect(await ids({ texto: 'pitagoras' })).toEqual([])
    expect(await ids({ texto: 'cruz' })).toEqual(['1'])
    expect(reads).toHaveLength(2)
  })

  it('un PDF cuyo texto todavía no se sacó aparece en cuanto está', async () => {
    const onDisk: Record<string, string> = {}
    material = new MaterialService(db, () => null, async (_comisionId, name) => onDisk[name] ?? null)
    await db.write((tx) => tx.run("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id = '1'"))

    expect(await ids({ texto: 'pitagoras' })).toEqual([])
    onDisk['1-vectores.pdf.txt'] = 'Pitágoras'
    expect(await ids({ texto: 'pitagoras' })).toEqual(['1'])
  })
})

describe('progreso', () => {
  it('cuenta los archivos de las materias seguidas, sin links ni videos, y lista los que faltan', () => {
    const progreso = material.progress()

    expect(progreso.bajados).toBe(0)
    expect(progreso.total).toBe(4)
    expect(progreso.porMateria).toEqual([
      { comisionId: '1001', materia: 'Álgebra', bajados: 0, total: 3, bytesEnLaPc: 0 },
      { comisionId: '1002', materia: 'Física', bajados: 0, total: 1, bytesEnLaPc: 0 }
    ])
    expect(progreso.faltan.map((f) => `${f.comisionId}/${f.id} ${f.estado}`)).toEqual([
      '1001/1 por-bajar',
      '1001/3 por-bajar',
      '1001/4 por-bajar',
      '1002/6 por-bajar'
    ])
  })

  it('muestra lo bajado, lo que se está bajando y lo que no se pudo bajar, con su motivo', async () => {
    const sql = (statement: string) => db.write((tx) => tx.run(statement))
    await sql("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id IN ('1', '6')")
    await sql("UPDATE material SET intentos = 1, fallo = 'MIeL respondió 404 al bajar el archivo' WHERE id = '3'")
    // Una versión vieja en la PC: MIeL muestra otra fecha, así que falta bajarla de nuevo.
    await sql("UPDATE material SET bajado_de = '2020-01-01|2048' WHERE id = '4'")
    let bajando: { comisionId: string; id: string } | null = { comisionId: '1001', id: '4' }
    material = new MaterialService(db, () => bajando)

    const estados = () =>
      material.get('1001')?.carpetas.flatMap((c) => c.secciones.flatMap((s) => s.elementos.map((e) => [e.id, e.estado, e.motivo])))
    expect(estados()).toEqual([
      ['1', 'bajado', null],
      ['2', null, null],
      ['3', 'no-se-pudo', 'MIeL respondió 404 al bajar el archivo'],
      ['4', 'bajando', null],
      ['5', null, null]
    ])

    bajando = null
    const progreso = material.progress()
    expect(progreso.bajados).toBe(2)
    expect(progreso.porMateria).toEqual([
      { comisionId: '1001', materia: 'Álgebra', bajados: 1, total: 3, bytesEnLaPc: 2048 },
      { comisionId: '1002', materia: 'Física', bajados: 1, total: 1, bytesEnLaPc: 2048 }
    ])
    expect(progreso.faltan.map((f) => `${f.id} ${f.estado}`)).toEqual(['3 no-se-pudo', '4 por-bajar'])
  })
})

describe('readBusqueda', () => {
  it('deja pasar una búsqueda bien formada', () => {
    const ok = { texto: 'guía', formatos: ['pdf'], obligatoria: true, desde: '2026-08-01', hasta: '2026-12-31', sinVer: true }

    expect(readBusqueda(ok)).toEqual(ok)
    expect(readBusqueda({ texto: '' })).toEqual({ texto: '' })
  })

  it('rechaza lo que no tiene la forma esperada', () => {
    expect(() => readBusqueda(null)).toThrow()
    expect(() => readBusqueda({ texto: 3 })).toThrow()
    expect(() => readBusqueda({ texto: 'x'.repeat(201) })).toThrow()
    expect(() => readBusqueda({ texto: '', formatos: ['exe'] })).toThrow()
    expect(() => readBusqueda({ texto: '', formatos: 'pdf' })).toThrow()
    expect(() => readBusqueda({ texto: '', obligatoria: 'si' })).toThrow()
    expect(() => readBusqueda({ texto: '', desde: '2026-02-31' })).toThrow()
    expect(() => readBusqueda({ texto: '', hasta: '31/12/2026' })).toThrow()
  })

  it('no deja pasar campos de más', () => {
    expect(readBusqueda({ texto: 'a', otro: 'b' })).toEqual({ texto: 'a' })
  })
})
