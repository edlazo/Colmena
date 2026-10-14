/**
 * Horarios de la sincronización automática. Todo en hora local de la PC.
 *
 * - De 23:00 a 07:00 no se sincroniza.
 * - La primera vuelta del día cae a una hora al azar entre las 07:00 y las 07:20.
 * - Después, una vuelta cada 12 a 28 minutos (20 minutos ± 40 %).
 * - Cerca de las 13:00, 17:00 y 21:00 hay una pausa; su inicio y su duración cambian cada día.
 * - La última vuelta del día cae a una hora al azar entre las 22:40 y las 23:00.
 */

const MINUTE = 60_000
const DAY_START = 7 * 60
const DAY_END = 23 * 60
const FIRST_WINDOW = 20
const LAST_WINDOW = 20
const BASE_INTERVAL = 20
const INTERVAL_JITTER = 0.4
const MIN_INTERVAL = BASE_INTERVAL * (1 - INTERVAL_JITTER)

/** Valores iniciales de las pausas; la especificación solo fija la hora aproximada. */
const PAUSES_AROUND = [13 * 60, 17 * 60, 21 * 60]
const PAUSE_SHIFT = 20
const PAUSE_MINUTES = { min: 30, max: 60 }

/** Al abrir la app se espera lo mismo que entre una página y la siguiente. */
const OPEN_DELAY_MS = { min: 3_000, max: 15_000 }

export interface Pause {
  start: Date
  end: Date
}

export interface DayPlan {
  first: Date
  last: Date
  pauses: Pause[]
}

export class SyncSchedule {
  private readonly random: () => number
  private readonly plans = new Map<string, DayPlan>()

  constructor(random: () => number = Math.random) {
    this.random = random
  }

  /** Plan del día de `date`. Se sortea una vez y no cambia mientras la app siga abierta. */
  planFor(date: Date): DayPlan {
    const key = `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`
    let plan = this.plans.get(key)
    if (!plan) {
      plan = {
        first: atMinute(date, DAY_START + this.random() * FIRST_WINDOW),
        last: atMinute(date, DAY_END - LAST_WINDOW + this.random() * LAST_WINDOW),
        pauses: PAUSES_AROUND.map((around) => {
          const start = around + this.between(-PAUSE_SHIFT, PAUSE_SHIFT)
          return {
            start: atMinute(date, start),
            end: atMinute(date, start + this.between(PAUSE_MINUTES.min, PAUSE_MINUTES.max))
          }
        })
      }
      this.plans.set(key, plan)
      // Solo hacen falta el día en curso y el siguiente: se descarta el más viejo.
      const oldest = this.plans.keys().next().value
      if (this.plans.size > 3 && oldest !== undefined) this.plans.delete(oldest)
    }
    return plan
  }

  /** ¿Es horario en el que la app puede sincronizar sola? */
  isDaytime(at: Date): boolean {
    const minute = at.getHours() * 60 + at.getMinutes()
    return minute >= DAY_START && minute < DAY_END
  }

  inPause(at: Date): boolean {
    return this.planFor(at).pauses.some((pause) => at >= pause.start && at < pause.end)
  }

  /**
   * Cuándo toca la próxima vuelta automática después de `at`, que es el momento en que
   * terminó la última vuelta o, si no corrió ninguna, el momento actual.
   */
  nextAfter(at: Date): Date {
    const plan = this.planFor(at)
    if (at.getHours() * 60 + at.getMinutes() < DAY_START) return plan.first

    // Desde un rato antes de la última vuelta ya no entra otra: se sigue al día siguiente.
    const lastCall = new Date(plan.last.getTime() - MIN_INTERVAL * MINUTE)
    if (at > lastCall) return this.planFor(nextDay(at)).first

    const interval = BASE_INTERVAL * (1 + INTERVAL_JITTER * (2 * this.random() - 1))
    let next = new Date(at.getTime() + interval * MINUTE)
    const pause = plan.pauses.find((p) => next >= p.start && next < p.end)
    if (pause) next = pause.end
    return next > lastCall ? plan.last : next
  }

  /**
   * Primera vuelta al abrir la app. De día sincroniza enseguida, salvo que la última
   * vuelta haya sido hace muy poco; de noche espera a la primera vuelta de la mañana.
   */
  onOpen(now: Date, lastRound: Date | null): Date {
    if (!this.isDaytime(now)) return this.nextAfter(now)

    const sinceLast = lastRound ? now.getTime() - lastRound.getTime() : Infinity
    if (lastRound && sinceLast >= 0 && sinceLast < MIN_INTERVAL * MINUTE) {
      const next = this.nextAfter(lastRound)
      if (next > now) return next
    }
    return new Date(now.getTime() + this.between(OPEN_DELAY_MS.min, OPEN_DELAY_MS.max))
  }

  private between(min: number, max: number): number {
    return min + this.random() * (max - min)
  }
}

/** Fecha de `day` a tantos minutos (con fracción) de la medianoche. */
function atMinute(day: Date, minute: number): Date {
  const date = new Date(day.getFullYear(), day.getMonth(), day.getDate())
  date.setMilliseconds(Math.round(minute * MINUTE))
  return date
}

function nextDay(day: Date): Date {
  return new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1)
}
