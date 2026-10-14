import type { BrakeState } from '../../../shared/brake'

const CLOCK = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } as const
const TIME = new Intl.DateTimeFormat('es-AR', CLOCK)
const DAY_AND_TIME = new Intl.DateTimeFormat('es-AR', { weekday: 'short', day: 'numeric', ...CLOCK })

export interface BrakeView {
  /** No sale ninguna petición a MIeL. */
  braked: boolean
  /**
   * "Detener todo" tiene sentido mientras el freno pueda levantarse solo: en marcha,
   * en la pausa por errores o en un límite diario.
   */
  canStop: boolean
  /** Por qué no se puede sincronizar ahora, para mostrar junto al botón. */
  reason: string | null
}

export function brakeView(brake: BrakeState | null): BrakeView {
  if (brake === null || brake.status === 'running') return { braked: false, canStop: true, reason: null }
  if (brake.status === 'cooling') {
    return { braked: true, canStop: true, reason: `En pausa por errores hasta las ${TIME.format(new Date(brake.until))}.` }
  }
  if (brake.until === null) return { braked: true, canStop: false, reason: 'Frenado: tocá "Reanudar" arriba.' }
  return { braked: true, canStop: true, reason: `Frenado hasta el ${DAY_AND_TIME.format(new Date(brake.until))}.` }
}
