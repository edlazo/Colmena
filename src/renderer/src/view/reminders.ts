import type { ReminderStatus } from '../../../shared/panel'
import type { Recordatorio } from '../../../shared/reminders'
import type { Tone } from './materias'
import { daysBetween, parseLocal } from './time'

/** Cómo se muestra cada estado: el tono de la etiqueta, su ícono y el texto. En el orden de la lista. */
export const STATUS: Record<ReminderStatus, { tone: Tone | 'honey'; icon: string; label: string }> = {
  por_verificar: { tone: 'honey', icon: 'help', label: 'Por verificar' },
  confirmado: { tone: 'ok', icon: 'event_available', label: 'Confirmado' },
  vencido: { tone: 'danger', icon: 'error', label: 'Vencido' },
  entregado: { tone: 'ok', icon: 'check_circle', label: 'Entregado' },
  descartado: { tone: 'neutral', icon: 'block', label: 'Descartado' }
}

export type ReminderFilter = 'todos' | ReminderStatus

export const FILTERS: { id: ReminderFilter; label: string }[] = [
  { id: 'todos', label: 'Todos' },
  ...(Object.keys(STATUS) as ReminderStatus[]).map((id) => ({ id, label: STATUS[id].label }))
]

export const byFilter = (list: Recordatorio[], filter: ReminderFilter) => (filter === 'todos' ? list : list.filter((r) => r.estado === filter))

/**
 * Darlo por entregado a mano, si sigue abierto o venció: en los grupales ("Lo entregó otro
 * compañero") y en los que no tienen práctica, porque MIeL no puede mostrar su entrega.
 */
export const canMarkDelivered = (r: Recordatorio) => (r.grupal || r.practica === null) && (r.estado === 'confirmado' || r.estado === 'vencido')

/** "Entregar": los enlazados a una práctica. Uno ya entregado también, porque MIeL suma la nueva como 2.ª entrega. */
export const canDeliver = (r: Recordatorio) => r.practicaId !== null && r.estado !== 'descartado'

/** "Entregar" va como acción principal salvo que falte confirmarlo o ya haya una entrega, que no se borra. */
export const deliverIsMain = (r: Recordatorio) => r.estado !== 'por_verificar' && r.estado !== 'entregado' && !r.entregadaEl

/**
 * "Volver a activar": uno descartado, o uno dado por entregado a mano por error. Los de una
 * práctica individual los marca MIeL: si se reactivaran, se volverían a marcar solos.
 */
export const canRestore = (r: Recordatorio) =>
  r.estado === 'descartado' || (r.estado === 'entregado' && (r.grupal || r.practica === null))

/** El texto y el ícono del botón para darlo por entregado. */
export const deliveredAction = (r: Recordatorio) =>
  r.grupal ? { label: 'Lo entregó otro compañero', icon: 'group' } : { label: 'Ya lo entregué', icon: 'check' }

const pad = (n: number) => String(n).padStart(2, '0')

/** "15/10 23:30". */
export function shortStamp(stamp: string): string {
  const d = parseLocal(stamp)
  return `${pad(d.getDate())}/${pad(d.getMonth() + 1)} ${pad(d.getHours())}:${pad(d.getMinutes())}`
}

/** "Matemática Discreta · 15/10 23:30 · PDF". */
export const reminderLine = (r: Recordatorio) => [r.materia ?? 'Sin materia', shortStamp(r.vence), r.formato].filter(Boolean).join(' · ')

/** "Faltan 9 días", "Falta 1 día", "Vence hoy", "Cerró ayer", "Cerró hace 13 días". */
export function remaining(vence: string, now: Date): string {
  const date = parseLocal(vence)
  if (date < now) {
    const ago = daysBetween(date, now)
    return ago === 0 ? 'Cerró hoy' : ago === 1 ? 'Cerró ayer' : `Cerró hace ${ago} días`
  }
  const days = daysBetween(now, date)
  return days === 0 ? 'Vence hoy' : days === 1 ? 'Falta 1 día' : `Faltan ${days} días`
}

/** La frase al lado de la etiqueta del detalle: qué significa el estado para los avisos. */
export function statusNote(r: Recordatorio): string {
  switch (r.estado) {
    case 'por_verificar':
      return 'Colmena encontró esta fecha y todavía no te va a avisar.'
    case 'confirmado':
      return 'Te avisamos 3 días, 1 día y 3 horas antes.'
    case 'entregado':
      return r.entregadaEl && /T\d{2}:\d{2}/.test(r.entregadaEl)
        ? `Se entregó el ${shortStamp(r.entregadaEl).replace(' ', ' a las ')}. Ya no te avisa.`
        : 'Entregado. Ya no te avisa.'
    case 'vencido':
      return r.practica ? 'Cerró sin ninguna entrega registrada en MIeL.' : 'Ya pasó la fecha.'
    case 'descartado':
      return 'Lo descartaste. No te avisa.'
  }
}
