import type { BrakeState } from '../../../shared/brake'
import type { SyncState } from '../../../shared/sync'
import { brakeView } from './brakeView'

const CLOCK = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } as const
const TIME = new Intl.DateTimeFormat('es-AR', CLOCK)
const DAY_AND_TIME = new Intl.DateTimeFormat('es-AR', { weekday: 'short', day: 'numeric', ...CLOCK })

/** Horario de la sincronización automática: de 07:00 a 23:00. */
const DAY_START = 7
const DAY_END = 23

export type SyncTone = 'ok' | 'running' | 'paused' | 'stopped' | 'error'

/** Lo que muestra la tarjeta de sincronización de la barra lateral. */
export interface SyncView {
  tone: SyncTone
  /** Ícono de Material Symbols dentro del hexágono. */
  icon: string
  title: string
  detail: string | null
  last: string
  next: string
  /** Error de la última vuelta, para mostrar debajo. */
  error: string | null
  /**
   * "Sincronizar ahora" solo existe en la copia de desarrollo contra el MIeL real, que sincroniza
   * con el botón. En la app instalada la sincronización es automática y no hay botón.
   */
  canSyncNow: boolean
}

/** Hora sola si es hoy; con el día si es otro. */
export function when(iso: string, now: Date = new Date()): string {
  const date = new Date(iso)
  return date.toDateString() === now.toDateString() ? TIME.format(date) : DAY_AND_TIME.format(date)
}

export function syncView(sync: SyncState | null, brake: BrakeState | null, now: Date = new Date()): SyncView | null {
  if (sync === null || sync.status === 'stopped') return null

  const { braked, reason } = brakeView(brake)
  const last = sync.lastAt ? when(sync.lastAt, now) : 'todavía no hubo'
  const base = { last, error: null, canSyncNow: false }

  if (braked) {
    const cooling = brake?.status === 'cooling'
    return {
      ...base,
      tone: cooling ? 'paused' : 'stopped',
      icon: cooling ? 'hourglass_top' : 'pause_circle',
      title: cooling ? 'En pausa por errores' : 'Sincronización detenida',
      detail: reason,
      next: 'frenada'
    }
  }

  if (sync.status === 'running') {
    return { ...base, tone: 'running', icon: 'sync', title: 'Sincronizando…', detail: null, next: 'ahora' }
  }

  const error = sync.lastError
  if (sync.status === 'manualOnly') {
    return {
      ...base,
      error,
      tone: error ? 'error' : 'ok',
      icon: error ? 'priority_high' : 'touch_app',
      title: 'Solo con el botón',
      detail: 'La sincronización automática está apagada en esta copia de desarrollo.',
      next: 'cuando toques Sincronizar ahora',
      canSyncNow: true
    }
  }

  const hour = now.getHours()
  if (hour >= DAY_END || hour < DAY_START) {
    return {
      ...base,
      error,
      tone: 'paused',
      icon: 'bedtime',
      title: 'En pausa por horario',
      detail: `Vuelve a las ${TIME.format(new Date(sync.nextAt))}`,
      next: when(sync.nextAt, now)
    }
  }

  return {
    ...base,
    error,
    tone: error ? 'error' : 'ok',
    icon: error ? 'priority_high' : 'sync',
    title: error ? 'La última vuelta falló' : 'Sincronización activa',
    detail: null,
    next: TIME.format(new Date(sync.nextAt))
  }
}
