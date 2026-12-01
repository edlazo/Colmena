import type { EventoDeMateria, MateriaDetalle, PasoDePractica, PracticaDeMateria, RecordatorioDeMateria } from '../../../shared/materias'
import { longDate, parseLocal, seenAt, type Urgency } from './time'

/**
 * Cómo se muestran las materias y sus prácticas. Las fechas de MIeL llegan como
 * `aaaa-mm-ddThh:mm[:ss]`, salvo cuando MIeL muestra algo que no es una fecha: ahí llega el texto.
 */

export type Tone = 'ok' | 'info' | 'warn' | 'danger' | 'neutral'

/** El tono de la etiqueta de una cuenta regresiva. Lo vencido va gris: ya no hay nada que apurar. */
export const URGENCY_TONE: Record<Urgency, Tone> = { danger: 'danger', warn: 'warn', neutral: 'neutral', past: 'neutral' }

/** Si ya tiene alguna entrega: la fecha de la lista de prácticas o una entrega en el historial. */
export const hasDelivery = (p: PracticaDeMateria) => Boolean(p.entrega) || p.historial.some((paso) => paso.tipo === 'entrega')

/** El formato anotado en un recordatorio enlazado a la práctica, para recordarlo al entregar. */
export const practicaFormato = (m: MateriaDetalle, practicaId: string) =>
  m.recordatorios.find((r) => r.practicaId === practicaId && r.formato)?.formato ?? null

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

/** En qué está una práctica: el estado de la corrección, si se entregó o si venció. La nota va aparte. */
export function practicaStatus(p: PracticaDeMateria, now: Date): PracticaStatus {
  if (p.estado) return { tone: 'info', icon: /^visto$/i.test(p.estado) ? 'visibility' : 'grading', label: sentence(p.estado) }
  if (p.nota) return { tone: 'ok', icon: 'check_circle', label: 'Corregida' }
  if (p.entrega) return { tone: 'ok', icon: 'check_circle', label: 'Entregada' }
  if (closed(p, now)) return { tone: 'danger', icon: 'event_busy', label: 'Vencida' }
  return { tone: 'neutral', icon: 'radio_button_unchecked', label: 'Sin entregar' }
}

/** Si ya pasó el cierre. Sin una fecha que se entienda, no se sabe: se toma como abierta. */
export const closed = (p: PracticaDeMateria, now: Date) => isStamp(p.vencimiento) && parseLocal(p.vencimiento) < now

/** Si lleva cuenta regresiva: mientras siga abierta, aunque ya tenga una entrega, porque se puede reentregar. */
export const counting = (p: PracticaDeMateria, now: Date): p is PracticaDeMateria & { vencimiento: string } =>
  isStamp(p.vencimiento) && !closed(p, now)

/** "Obligatoria · Grupal · Nota 8". La fecha la dice la cuenta regresiva. */
export function practicaLine(p: PracticaDeMateria): string {
  return [p.tipo, modalidad(p), p.nota && `Nota ${p.nota}`].filter(Boolean).join(' · ')
}

/**
 * Grupal si alguna entrega fue de un grupo o si MIeL lo dice en el nombre.
 * shortcut: MIeL no marca las individuales; si aparece una grupal sin "grupal" en el nombre y sin entregas, se ve como individual.
 */
export const modalidad = (p: PracticaDeMateria) => (grupo(p.historial) || /grupal/i.test(p.nombre) ? 'Grupal' : 'Individual')

/** "Ana Ficción · Tutor/a": quién escribe en la materia, del último mensaje que diga su rol. */
export function docente(m: MateriaDetalle): string | null {
  const mensaje = m.mensajes.find((x) => x.rol !== null)
  if (mensaje) return `${personName(mensaje.remitente)} · ${mensaje.rol}`
  const publicacion = m.publicaciones[0]
  return publicacion ? personName(publicacion.autor) : null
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

/** "FICCIÓN, ANA" → "Ana Ficción". Si no tiene coma, queda como está. */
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
