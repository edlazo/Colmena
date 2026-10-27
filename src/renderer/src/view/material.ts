import type { ArchivoPorBajar, BusquedaDeMaterial, CarpetaDeMaterial, ElementoDeMaterial, FormatoDeMaterial, MaterialDeMateria, ProgresoDeMaterial, ResultadoDeMaterial } from '../../../shared/material'
import { fileSize } from './delivery'
import type { Tone } from './materias'

/** Cómo se muestra el material: formato de cada elemento, estado de la bajada, búsqueda y progreso. */

export interface Kind {
  icon: string
  label: string
  /** Se ve dentro de Colmena; el resto se abre con su programa de Windows o en el navegador. */
  visor: boolean
}

const KINDS: Record<FormatoDeMaterial, Kind> = {
  pdf: { icon: 'picture_as_pdf', label: 'PDF', visor: true },
  imagen: { icon: 'image', label: 'Imagen', visor: true },
  documento: { icon: 'description', label: 'Documento', visor: false },
  presentacion: { icon: 'slideshow', label: 'Presentación', visor: false },
  planilla: { icon: 'table_chart', label: 'Planilla', visor: false },
  comprimido: { icon: 'folder_zip', label: 'Comprimido', visor: false },
  otro: { icon: 'draft', label: 'Archivo', visor: false },
  link: { icon: 'link', label: 'Link', visor: false },
  video: { icon: 'smart_display', label: 'Video', visor: false }
}

export const itemKind = (formato: FormatoDeMaterial): Kind => KINDS[formato]

/** "PDF · subido el 05/10 · 1,8 MB". */
export function itemMeta(e: ElementoDeMaterial): string {
  const [, mm, dd] = e.subida.split('-')
  return [itemKind(e.formato).label, `subido el ${dd}/${mm}`, e.bytes === null ? null : fileSize(e.bytes)].filter(Boolean).join(' · ')
}

/** El estado de la bajada de un archivo. Los links y videos no se bajan: se abren en el navegador. */
export function downloadTag(e: ElementoDeMaterial): { tone: Tone; icon: string; label: string } {
  switch (e.estado) {
    case 'por-bajar':
      return { tone: 'neutral', icon: 'cloud_download', label: 'Por bajar' }
    case 'bajando':
      return { tone: 'info', icon: 'downloading', label: 'Bajando' }
    case 'bajado':
      return { tone: 'neutral', icon: 'download_done', label: 'Bajado' }
    case 'no-se-pudo':
      return { tone: 'danger', icon: 'error', label: 'No se pudo bajar' }
    case null:
      return { tone: 'neutral', icon: 'open_in_new', label: 'En el navegador' }
  }
}

const elementsOf = (c: CarpetaDeMaterial) => c.secciones.flatMap((s) => s.elementos)

export function folderCounts(c: CarpetaDeMaterial): { elementos: number; sinVer: number } {
  const elementos = elementsOf(c)
  return { elementos: elementos.length, sinVer: elementos.filter((e) => e.sinVer).length }
}

/**
 * La cabecera de la pestaña de una materia: cuánto falta bajar, o cuántos no se pudieron bajar si es
 * lo único que falta. `null` si ya está todo. Los links y videos no se bajan.
 */
export function materiaHead(m: MaterialDeMateria): { texto: string; porcentaje: number | null } | null {
  const archivos = m.carpetas.flatMap(elementsOf).filter((e) => e.estado !== null)
  const bajados = archivos.filter((e) => e.estado === 'bajado').length
  const fallidos = archivos.filter((e) => e.estado === 'no-se-pudo').length
  if (bajados === archivos.length) return null
  if (fallidos > 0 && bajados + fallidos === archivos.length)
    return { texto: fallidos === 1 ? '1 archivo no se pudo bajar' : `${fallidos} archivos no se pudieron bajar`, porcentaje: null }
  return { texto: `Bajando: ${bajados} de ${archivos.length}`, porcentaje: Math.round((bajados / archivos.length) * 100) }
}

export interface ProgressView {
  /** `vacio`: todavía no hay nada que bajar, no se muestra. */
  estado: 'vacio' | 'bajando' | 'fallas' | 'completo'
  titulo: string
  texto: string | null
  ocupa: string
  porcentaje: number
  /** Los que no se pudieron bajar, para "Ver cuáles". */
  fallidos: ArchivoPorBajar[]
}

/** La tarjeta de arriba de la sección Material. */
export function progressView(p: ProgresoDeMaterial): ProgressView {
  const bytes = p.porMateria.reduce((sum, m) => sum + m.bytesEnLaPc, 0)
  const base = {
    titulo: `Bajando material: ${p.bajados} de ${p.total}`,
    ocupa: `Ocupa ${fileSize(bytes)} en la PC`,
    porcentaje: p.total === 0 ? 0 : Math.round((p.bajados / p.total) * 100),
    fallidos: p.faltan.filter((f) => f.estado === 'no-se-pudo')
  }
  const n = base.fallidos.length
  if (p.total === 0) return { ...base, estado: 'vacio', texto: null }
  if (p.bajados === p.total) return { ...base, estado: 'completo', titulo: `Material al día: ${p.total} archivos`, texto: null }
  if (n > 0) {
    const texto = n === 1 ? '1 archivo no se pudo bajar: se vuelve a intentar en la próxima vuelta.' : `${n} archivos no se pudieron bajar: se vuelven a intentar en la próxima vuelta.`
    return { ...base, estado: 'fallas', texto }
  }
  return { ...base, estado: 'bajando', texto: 'Se baja de a poco, hasta 5 archivos por vuelta, para no cargar a MIeL. Lo que abras antes se baja en el momento.' }
}

/** Lo elegido en la sección Material. */
export interface Filtros {
  texto: string
  formato: FormatoDeMaterial | 'todos'
  obligatoria: boolean
  sinVer: boolean
  subido: 'siempre' | 'semana' | 'mes'
}

const pad = (n: number) => String(n).padStart(2, '0')

/** Los filtros como los pide `material.search`: lo que está apagado no se manda. */
export function busqueda(f: Filtros, now: Date): BusquedaDeMaterial {
  const b: BusquedaDeMaterial = { texto: f.texto.trim() }
  if (f.formato !== 'todos') b.formatos = [f.formato]
  if (f.obligatoria) b.obligatoria = true
  if (f.sinVer) b.sinVer = true
  if (f.subido !== 'siempre') {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (f.subido === 'semana' ? 7 : 30))
    b.desde = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
  }
  return b
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`

/** "5 elementos sin ver con “caja blanca”, en 2 materias", según la búsqueda que trajo esos resultados. */
export function resultsTitle(results: ResultadoDeMaterial[], b: Pick<BusquedaDeMaterial, 'texto' | 'sinVer'>): string {
  const materias = plural(new Set(results.map((r) => r.comisionId)).size, 'materia', 'materias')
  const sinVer = b.sinVer ? ' sin ver' : ''
  if (results.length === 0) return `Ningún elemento${sinVer}${b.texto ? ` con “${b.texto}”` : ''}`
  const que = `${plural(results.length, 'elemento', 'elementos')}${sinVer}`
  return b.texto ? `${que} con “${b.texto}”, en ${materias}` : `${que} en ${materias}`
}
