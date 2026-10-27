import type { AppNotification, NotificationKind } from '../../../shared/notifications'

export type NotificationFilter = 'todas' | 'sin_leer' | 'entregas' | 'docentes'

/** Qué entra en cada filtro del historial. */
const FILTERS: Record<NotificationFilter, (n: AppNotification) => boolean> = {
  todas: () => true,
  sin_leer: (n) => !n.leida,
  entregas: (n) => n.tipo === 'entrega' || n.tipo === 'recordatorio' || n.tipo === 'prorroga',
  docentes: (n) => n.tipo === 'docente' || n.tipo === 'correccion' || n.tipo === 'practica'
}

export interface NotificationGroup {
  /** "Hoy", "Ayer" o "lunes 12/10". */
  dia: string
  items: AppNotification[]
}

const WEEKDAYS = ['domingo', 'lunes', 'martes', 'miércoles', 'jueves', 'viernes', 'sábado']
const pad = (n: number) => String(n).padStart(2, '0')
const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()

/** Filtra el historial y lo agrupa por día, del más reciente al más viejo. */
export function groupByDay(list: AppNotification[], filter: NotificationFilter, now: Date): NotificationGroup[] {
  const groups: NotificationGroup[] = []
  for (const n of list.filter(FILTERS[filter])) {
    const date = new Date(n.creadaEl)
    const days = Math.round((startOfDay(now) - startOfDay(date)) / 86_400_000)
    const dia = days === 0 ? 'Hoy' : days === 1 ? 'Ayer' : `${WEEKDAYS[date.getDay()]} ${pad(date.getDate())}/${pad(date.getMonth() + 1)}`
    const last = groups[groups.length - 1]
    if (last && last.dia === dia) last.items.push(n)
    else groups.push({ dia, items: [n] })
  }
  return groups
}

/** Ícono de Material Symbols y colores del hexágono de cada tipo. */
export const KIND_STYLE: Record<NotificationKind, { icon: string; background: string; color: string }> = {
  recordatorio: { icon: 'event_upcoming', background: 'var(--honey-soft)', color: 'var(--honey-ink)' },
  entrega: { icon: 'alarm', background: 'var(--danger-soft)', color: 'var(--danger)' },
  prorroga: { icon: 'update', background: 'var(--info-soft)', color: 'var(--info)' },
  practica: { icon: 'assignment_add', background: 'var(--brand-ink)', color: 'var(--on-brand)' },
  docente: { icon: 'mail', background: 'var(--brand-soft)', color: 'var(--brand-ink)' },
  correccion: { icon: 'grading', background: 'var(--info-soft)', color: 'var(--info)' },
  freno: { icon: 'pause_circle', background: 'var(--danger)', color: 'var(--on-danger)' },
  registrada: { icon: 'task_alt', background: 'var(--brand-ink)', color: 'var(--on-brand)' },
  material: { icon: 'library_books', background: 'var(--brand-soft)', color: 'var(--brand-ink)' }
}

/**
 * Con la ventana de Colmena al frente, las novedades salen solo como aviso en la app,
 * para no repetirlas. Las entregas cercanas y el freno salen siempre también en Windows.
 */
export function alsoInWindows(tipo: NotificationKind, windowFocused: boolean): boolean {
  return !windowFocused || tipo === 'entrega' || tipo === 'freno'
}
