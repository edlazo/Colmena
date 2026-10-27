import { describe, expect, it } from 'vitest'
import { busqueda, downloadTag, folderCounts, itemKind, itemMeta, materiaHead, progressView, resultsTitle, type Filtros } from '../src/renderer/src/view/material'
import type { ElementoDeMaterial, MaterialDeMateria, ProgresoDeMaterial, ResultadoDeMaterial } from '../src/shared/material'

const NOW = new Date(2026, 9, 14, 15, 2)

const item = (over: Partial<ElementoDeMaterial> = {}): ElementoDeMaterial => ({
  id: '70001',
  formato: 'pdf',
  nombre: 'Clase 7: Cobertura de ramas',
  descripcion: null,
  lectura: 'Obligatoria',
  subida: '2026-10-05',
  bytes: 1887437,
  estado: 'bajado',
  motivo: null,
  sinVer: false,
  ...over
})

const materia: MaterialDeMateria = {
  comisionId: '1001',
  leidoEl: '2026-10-14T09:00:00',
  carpetas: [
    {
      nombre: 'Unidad 3: Pruebas de caja blanca',
      descripcion: null,
      secciones: [
        { nombre: 'Clases', descripcion: null, elementos: [item({ id: '1', sinVer: true }), item({ id: '2', estado: 'por-bajar' })] },
        { nombre: 'Videos', descripcion: null, elementos: [item({ id: '3', formato: 'video', bytes: null, estado: null, sinVer: true })] }
      ]
    }
  ]
}

const sinFiltros: Filtros = { texto: '', formato: 'todos', obligatoria: false, sinVer: false, subido: 'siempre' }

describe('itemKind', () => {
  it('cada formato con su ícono; los PDF y las imágenes se ven en Colmena', () => {
    expect(itemKind('pdf')).toEqual({ icon: 'picture_as_pdf', label: 'PDF', visor: true })
    expect(itemKind('imagen')).toMatchObject({ label: 'Imagen', visor: true })
    expect(itemKind('documento')).toMatchObject({ label: 'Documento', visor: false })
    expect(itemKind('presentacion')).toMatchObject({ label: 'Presentación', visor: false })
    expect(itemKind('comprimido')).toMatchObject({ label: 'Comprimido', visor: false })
    expect(itemKind('video')).toMatchObject({ label: 'Video', visor: false })
  })
})

describe('itemMeta', () => {
  it('formato, fecha de subida y tamaño', () => {
    expect(itemMeta(item())).toBe('PDF · subido el 05/10 · 1,8 MB')
    expect(itemMeta(item({ formato: 'video', bytes: null }))).toBe('Video · subido el 05/10')
  })
})

describe('downloadTag', () => {
  it('un estado por bajada; los links y videos dicen que se abren en el navegador', () => {
    expect(downloadTag(item({ estado: 'por-bajar' }))).toMatchObject({ tone: 'neutral', label: 'Por bajar' })
    expect(downloadTag(item({ estado: 'bajando' }))).toMatchObject({ tone: 'info', label: 'Bajando' })
    expect(downloadTag(item({ estado: 'bajado' }))).toMatchObject({ tone: 'neutral', label: 'Bajado' })
    expect(downloadTag(item({ estado: 'no-se-pudo' }))).toMatchObject({ tone: 'danger', label: 'No se pudo bajar' })
    expect(downloadTag(item({ formato: 'link', estado: null }))).toMatchObject({ label: 'En el navegador' })
  })
})

describe('folderCounts', () => {
  it('cuenta elementos y sin ver de todas sus secciones', () => {
    expect(folderCounts(materia.carpetas[0]!)).toEqual({ elementos: 3, sinVer: 2 })
  })
})

describe('materiaHead', () => {
  const con = (estados: (ElementoDeMaterial['estado'])[]): MaterialDeMateria => ({
    ...materia,
    carpetas: [{ nombre: 'C', descripcion: null, secciones: [{ nombre: 'S', descripcion: null, elementos: estados.map((estado, i) => item({ id: String(i), estado })) }] }]
  })

  it('cuánto falta bajar de la materia, sin contar links ni videos', () => {
    expect(materiaHead(materia)).toEqual({ texto: 'Bajando: 1 de 2', porcentaje: 50 })
  })

  it('si lo que falta no se pudo bajar, lo dice en vez de "Bajando"', () => {
    expect(materiaHead(con(['bajado', 'no-se-pudo']))).toEqual({ texto: '1 archivo no se pudo bajar', porcentaje: null })
    expect(materiaHead(con(['no-se-pudo', 'no-se-pudo', 'por-bajar']))).toMatchObject({ texto: 'Bajando: 0 de 3' })
  })

  it('nada cuando ya está todo bajado o no hay archivos', () => {
    expect(materiaHead(con(['bajado', null]))).toBeNull()
    expect(materiaHead(con([null]))).toBeNull()
  })
})

describe('progressView', () => {
  const p = (over: Partial<ProgresoDeMaterial> = {}): ProgresoDeMaterial => ({
    bajados: 120,
    total: 290,
    porMateria: [
      { comisionId: '1001', materia: 'Principios de Calidad de Software', bajados: 59, total: 59, bytesEnLaPc: 45 * 1024 * 1024 },
      { comisionId: '1002', materia: 'Matemática Discreta', bajados: 61, total: 231, bytesEnLaPc: 43 * 1024 * 1024 }
    ],
    faltan: [],
    ...over
  })
  const falla = { comisionId: '1002', materia: 'Matemática Discreta', id: '9', nombre: 'Guía', estado: 'no-se-pudo' as const }

  it('bajando: cuánto falta y cuánto ocupa entre todas las materias', () => {
    expect(progressView(p())).toMatchObject({ estado: 'bajando', titulo: 'Bajando material: 120 de 290', ocupa: 'Ocupa 88 MB en la PC', porcentaje: 41 })
  })

  it('con fallas o al día', () => {
    const fallas = progressView(p({ faltan: [falla, { ...falla, id: '8' }, { ...falla, id: '7', estado: 'por-bajar' }] }))
    expect(fallas).toMatchObject({ estado: 'fallas', texto: '2 archivos no se pudieron bajar: se vuelven a intentar en la próxima vuelta.' })
    expect(fallas.fallidos.map((f) => f.id)).toEqual(['9', '8'])
    expect(progressView(p({ bajados: 290 }))).toMatchObject({ estado: 'completo', titulo: 'Material al día: 290 archivos' })
  })

  it('sin nada que bajar todavía no se muestra', () => {
    expect(progressView(p({ total: 0, bajados: 0, porMateria: [] }))).toMatchObject({ estado: 'vacio', porcentaje: 0 })
  })
})

describe('busqueda', () => {
  it('sin filtros, solo el texto', () => {
    expect(busqueda({ ...sinFiltros, texto: ' caja ' }, NOW)).toEqual({ texto: 'caja' })
  })

  it('cada filtro prendido se manda; la fecha de subida va como "desde"', () => {
    expect(busqueda({ texto: '', formato: 'pdf', obligatoria: true, sinVer: true, subido: 'semana' }, NOW)).toEqual({
      texto: '',
      formatos: ['pdf'],
      obligatoria: true,
      sinVer: true,
      desde: '2026-10-07'
    })
    expect(busqueda({ ...sinFiltros, subido: 'mes' }, NOW).desde).toBe('2026-09-14')
  })
})

describe('resultsTitle', () => {
  const r = (comisionId: string): ResultadoDeMaterial => ({ ...item(), comisionId, materia: 'X', carpeta: 'C', seccion: 'S' })

  it('cuántos y en cuántas materias, con lo que se buscó', () => {
    expect(resultsTitle([r('1'), r('1'), r('2')], { texto: '' })).toBe('3 elementos en 2 materias')
    expect(resultsTitle([r('1')], { texto: 'relaciones' })).toBe('1 elemento con “relaciones”, en 1 materia')
    expect(resultsTitle([r('1'), r('1')], { texto: 'caja', sinVer: true })).toBe('2 elementos sin ver con “caja”, en 1 materia')
    expect(resultsTitle([], { texto: 'caja gris' })).toBe('Ningún elemento con “caja gris”')
  })
})
