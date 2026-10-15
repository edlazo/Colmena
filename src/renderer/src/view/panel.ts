import type { PanelData, ReminderSource, UpcomingDelivery, WhileClosed } from '../../../shared/panel'
import { parseLocal } from './time'

/** La entrega que va destacada: la más cercana que todavía no se entregó. */
export function nextDelivery(data: PanelData): UpcomingDelivery | null {
  return data.proximas.find((p) => p.estado !== 'entregado') ?? null
}

/** La frase debajo del saludo: "Tenés una entrega hoy y 2 recordatorios para revisar." */
export function panelSummary(data: PanelData, now: Date): string {
  const today = data.proximas.filter((p) => p.estado !== 'entregado' && sameDay(parseLocal(p.vence), now)).length
  const toCheck = data.porVerificar.length + data.prorrogas.length
  const parts: string[] = []
  if (today > 0) parts.push(today === 1 ? 'una entrega hoy' : `${today} entregas hoy`)
  if (toCheck > 0) parts.push(toCheck === 1 ? 'un recordatorio para revisar' : `${toCheck} recordatorios para revisar`)
  if (parts.length === 0) return data.proximas.length > 0 ? 'No tenés entregas hoy.' : 'No tenés entregas próximas.'
  return `Tenés ${parts.join(' y ')}.`
}

/** "3 mensajes, 2 publicaciones en foros, 1 práctica nueva y 1 corrección". */
export function whileClosedList(w: WhileClosed): string {
  const items = [
    count(w.mensajes, 'mensaje', 'mensajes'),
    count(w.publicaciones, 'publicación en foros', 'publicaciones en foros'),
    count(w.practicas, 'práctica nueva', 'prácticas nuevas'),
    count(w.correcciones, 'corrección', 'correcciones')
  ].filter((x): x is string => x !== null)
  return items.length === 1 ? items[0]! : `${items.slice(0, -1).join(', ')} y ${items[items.length - 1]}`
}

/** "llegó" si llegó una sola cosa, "llegaron" si fueron más. */
export const whileClosedVerb = (w: WhileClosed) => (w.mensajes + w.publicaciones + w.practicas + w.correcciones === 1 ? 'llegó' : 'llegaron')

/** De dónde salió un recordatorio, para mostrar arriba del texto original. */
export function sourceLabel(source: ReminderSource | null): string {
  if (!source) return 'Detectado en MIeL'
  switch (source.tipo) {
    case 'mensaje':
      return source.autor ? `En un mensaje de ${source.autor}` : 'En un mensaje'
    case 'foro':
      return source.autor ? `En el foro, publicado por ${source.autor}` : 'En el foro'
    case 'practica':
      return 'En el vencimiento de la práctica en MIeL'
    case 'evento':
      return 'En el calendario de MIeL'
    case 'correccion':
      return source.autor ? `En la corrección de ${source.autor}` : 'En una corrección'
  }
}

export interface TextPart {
  text: string
  /** La fecha (y la hora, si está pegada) que se resalta. */
  mark: boolean
}

const MONTHS = 'enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|setiembre|octubre|noviembre|diciembre'
const DAYS = 'lunes|martes|miércoles|miercoles|jueves|viernes|sábado|sabado|domingo'
const DATE = new RegExp(
  String.raw`(?:(?:${DAYS})\s+)?\b\d{1,2}(?:\/\d{1,2}(?:\/\d{2,4})?|\s+de\s+(?:${MONTHS})(?:\s+de\s+\d{4})?)(?:,?\s+(?:a\s+las\s+|hasta\s+las\s+)?\d{1,2}(?:[:.]\d{2})?\s*(?:hs?\.?|horas)?)?`,
  'gi'
)

/** Parte el texto del docente para resaltar las fechas. */
export function highlightDates(text: string): TextPart[] {
  const parts: TextPart[] = []
  let last = 0
  for (const match of text.matchAll(DATE)) {
    const start = match.index ?? 0
    if (start > last) parts.push({ text: text.slice(last, start), mark: false })
    parts.push({ text: match[0].trimEnd(), mark: true })
    last = start + match[0].trimEnd().length
  }
  if (last < text.length) parts.push({ text: text.slice(last), mark: false })
  return parts
}

function count(n: number, one: string, many: string): string | null {
  if (n === 0) return null
  return n === 1 ? `1 ${one}` : `${n} ${many}`
}

function sameDay(a: Date, b: Date): boolean {
  return a.toDateString() === b.toDateString()
}
