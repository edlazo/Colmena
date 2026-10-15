import type { EventoDeMateria, PasoDePractica, PracticaDeMateria, RecordatorioDeMateria } from '../../../shared/materias'
import { longDate, parseLocal, seenAt } from './time'

/**
 * Cómo se muestran las materias y sus prácticas. Las fechas de MIeL llegan como
 * `aaaa-mm-ddThh:mm[:ss]`, salvo cuando MIeL muestra algo que no es una fecha: ahí llega el texto.
 */

export type Tone = 'ok' | 'info' | 'warn' | 'danger' | 'neutral'

export interface PracticaStatus {
  tone: Tone
  icon: string
  label: string
}

/** `true` si es una fecha con hora; si no, es el texto que mostró MIeL. */
export const isStamp = (value: string | null): value is string => value !== null && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(value)

/** MIeL escribe los estados en mayúsculas: "A CORREGIR" → "A corregir". */
export const sentence = (value: string) => value.charAt(0).toUpperCase() + value.slice(1).toLowerCase()

/** Cuándo llegó un mensaje o una publicación: "Hoy 11:05", "Ayer 23:58", "Jue 08/10". */
export function postedAt(stamp: string, now: Date): string {
  const seen = seenAt(stamp, now)
  return sentence(/^\d/.test(seen) ? `hoy ${seen}` : seen)
}

/** "29/09". */
const dayMonth = (stamp: string) => `${stamp.slice(8, 10)}/${stamp.slice(5, 7)}`

/** Lo más importante de una práctica en una etiqueta: la nota, la corrección, la entrega o si venció. */
export function practicaStatus(p: PracticaDeMateria, now: Date): PracticaStatus {
  if (p.nota) return { tone: 'ok', icon: 'check_circle', label: p.estado ? `${sentence(p.estado)}, nota ${p.nota}` : `Nota ${p.nota}` }
  if (p.estado) return { tone: 'info', icon: 'grading', label: sentence(p.estado) }
  if (p.entrega) return { tone: 'ok', icon: 'check_circle', label: isStamp(p.entrega) ? `Entregada el ${dayMonth(p.entrega)}` : 'Entregada' }
  if (closed(p, now)) return { tone: 'danger', icon: 'event_busy', label: 'Vencida' }
  return { tone: 'neutral', icon: 'radio_button_unchecked', label: 'Sin entregar' }
}

/** Si ya pasó el cierre. Sin una fecha que se entienda, no se sabe: se toma como abierta. */
export const closed = (p: PracticaDeMateria, now: Date) => isStamp(p.vencimiento) && parseLocal(p.vencimiento) < now

/** Si lleva cuenta regresiva: mientras siga abierta, aunque ya tenga una entrega, porque se puede reentregar. */
export const counting = (p: PracticaDeMateria, now: Date): p is PracticaDeMateria & { vencimiento: string } =>
  isStamp(p.vencimiento) && !closed(p, now)

/** "Unidad 3. Obligatoria. Vence el viernes 16/10 a las 23:59". */
export function practicaLine(p: PracticaDeMateria, now: Date): string {
  return [p.unidad, p.tipo, deadline(p, now)].filter(Boolean).join('. ')
}

/** "Vence el viernes 16/10 a las 23:59", "Cerró el ...", o lo que haya mostrado MIeL. */
export function deadline(p: PracticaDeMateria, now: Date): string {
  if (p.vencimiento === null) return 'Sin fecha de cierre'
  if (!isStamp(p.vencimiento)) return `Cierre: ${p.vencimiento}`
  return `${closed(p, now) ? 'Cerró' : 'Vence'} el ${longDate(p.vencimiento)}`
}

/** El historial en el orden en que pasó, de la primera entrega a la última corrección. */
export const inOrder = (historial: PasoDePractica[]) => [...historial].reverse()

/** El grupo de la entrega más reciente que lo diga. */
export const grupo = (historial: PasoDePractica[]) =>
  historial.find((p): p is Extract<PasoDePractica, { tipo: 'entrega' }> => p.tipo === 'entrega' && p.grupo !== null)?.grupo ?? null

/** "RÍOS, PAULA" → "Paula Ríos". Si no tiene coma, queda como está. */
export function personName(value: string): string {
  const [last, first] = value.split(',').map((s) => s.trim())
  if (!first || !last) return value
  const cap = (s: string) => s.toLowerCase().replace(/(^|[\s-])\p{L}/gu, (c) => c.toUpperCase())
  return `${cap(first)} ${cap(last)}`
}

export type CalendarItem =
  | { tipo: 'evento'; fecha: string; titulo: string; detalle: string }
  | { tipo: 'recordatorio'; fecha: string; titulo: string; estado: RecordatorioDeMateria['estado'] }

/** Eventos y recordatorios de la materia juntos, por fecha. */
export function calendar(eventos: EventoDeMateria[], recordatorios: RecordatorioDeMateria[]): CalendarItem[] {
  const items: CalendarItem[] = [
    ...eventos.map((e) => ({ tipo: 'evento' as const, fecha: e.fecha, titulo: e.nombre, detalle: [e.lugar, e.horario].filter(Boolean).join('. ') })),
    ...recordatorios.map((r) => ({ tipo: 'recordatorio' as const, fecha: r.vence, titulo: r.titulo, estado: r.estado }))
  ]
  return items.sort((a, b) => a.fecha.localeCompare(b.fecha))
}
