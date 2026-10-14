import { describe, expect, it } from 'vitest'
import { SyncSchedule, type DayPlan } from '../src/core/sync/schedule'

const MINUTE = 60_000

/** Hora local del 14 de octubre de 2026 (o del día indicado). */
const at = (hour: number, minute = 0, second = 0, day = 14) => new Date(2026, 9, day, hour, minute, second)
const minuteOfDay = (date: Date) => date.getHours() * 60 + date.getMinutes() + date.getSeconds() / 60

/**
 * Con el azar clavado en la mitad: primera vuelta 07:10, última 22:50, intervalo de 20 minutos,
 * pausas 13:00-13:45, 17:00-17:45 y 21:00-21:45, y 9 segundos de espera al abrir.
 */
const steady = () => new SyncSchedule(() => 0.5)

/** Generador con semilla, para repetir siempre la misma secuencia "al azar". */
function seeded(seed: number): () => number {
  let state = seed
  return () => {
    state = (state + 0x6d2b79f5) | 0
    let t = Math.imul(state ^ (state >>> 15), 1 | state)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

describe('plan del día', () => {
  it('sortea la primera vuelta entre 07:00 y 07:20 y la última entre 22:40 y 23:00', () => {
    expect(new SyncSchedule(() => 0).planFor(at(10)).first).toEqual(at(7, 0))
    expect(new SyncSchedule(() => 0).planFor(at(10)).last).toEqual(at(22, 40))
    expect(steady().planFor(at(10)).first).toEqual(at(7, 10))
    expect(steady().planFor(at(10)).last).toEqual(at(22, 50))
  })

  it('pone una pausa cerca de las 13:00, las 17:00 y las 21:00', () => {
    expect(steady().planFor(at(10)).pauses).toEqual([
      { start: at(13, 0), end: at(13, 45) },
      { start: at(17, 0), end: at(17, 45) },
      { start: at(21, 0), end: at(21, 45) }
    ])
  })

  it('no cambia durante el día, pero sí de un día al otro', () => {
    const schedule = new SyncSchedule(seeded(7))

    expect(schedule.planFor(at(9))).toBe(schedule.planFor(at(18)))
    expect(schedule.planFor(at(9)).first.getMinutes()).not.toBe(schedule.planFor(at(9, 0, 0, 15)).first.getMinutes())
  })
})

describe('nextAfter', () => {
  it('de día, la próxima vuelta llega entre 12 y 28 minutos después', () => {
    expect(new SyncSchedule(() => 0).nextAfter(at(10))).toEqual(at(10, 12))
    expect(steady().nextAfter(at(10))).toEqual(at(10, 20))
    expect(new SyncSchedule(() => 0.999999).nextAfter(at(10)).getTime()).toBeLessThan(at(10, 28).getTime())
  })

  it('de madrugada espera a la primera vuelta de la mañana', () => {
    expect(steady().nextAfter(at(2, 30))).toEqual(at(7, 10))
  })

  it('si la próxima cae en una pausa, pasa al final de la pausa', () => {
    expect(steady().nextAfter(at(12, 45))).toEqual(at(13, 45))
    expect(steady().nextAfter(at(13, 10))).toEqual(at(13, 45))
  })

  it('cerca del cierre, la próxima es la última vuelta del día', () => {
    expect(steady().nextAfter(at(22, 25))).toEqual(at(22, 50))
  })

  it('después de la última vuelta sigue al otro día', () => {
    expect(steady().nextAfter(at(22, 50))).toEqual(at(7, 10, 0, 15))
    expect(steady().nextAfter(at(23, 30))).toEqual(at(7, 10, 0, 15))
  })
})

describe('onOpen', () => {
  it('de día sincroniza enseguida, a los pocos segundos', () => {
    expect(steady().onOpen(at(10), null)).toEqual(at(10, 0, 9))
    expect(steady().onOpen(at(10), at(8))).toEqual(at(10, 0, 9))
  })

  it('si la última vuelta fue hace muy poco, respeta el intervalo', () => {
    expect(steady().onOpen(at(10), at(9, 55))).toEqual(at(10, 15))
  })

  it('de noche espera a la mañana', () => {
    expect(steady().onOpen(at(1), at(0, 55))).toEqual(at(7, 10))
    expect(steady().onOpen(at(23, 5), null)).toEqual(at(7, 10, 0, 15))
  })
})

describe('un mes de vueltas con horarios al azar', () => {
  const schedule = new SyncSchedule(seeded(2026))
  // De cada día se guarda el plan vigente en ese momento: el planificador descarta los días viejos.
  const days = new Map<number, { plan: DayPlan; rounds: Date[] }>()
  let time = at(0, 0, 0, 1)
  for (;;) {
    time = schedule.nextAfter(time)
    if (time.getDate() > 30) break
    const day = days.get(time.getDate()) ?? { plan: schedule.planFor(time), rounds: [] }
    day.rounds.push(time)
    days.set(time.getDate(), day)
  }

  it('ninguna vuelta cae de noche ni dentro de una pausa', () => {
    expect(days.size).toBe(30)
    for (const { plan, rounds } of days.values()) {
      for (const round of rounds) {
        expect(schedule.isDaytime(round)).toBe(true)
        expect(plan.pauses.some((p) => round >= p.start && round < p.end)).toBe(false)
      }
    }
  })

  it('cada día empieza entre 07:00 y 07:20 y termina entre 22:40 y 23:00', () => {
    for (const { rounds } of days.values()) {
      expect(minuteOfDay(rounds[0]!)).toBeGreaterThanOrEqual(7 * 60)
      expect(minuteOfDay(rounds[0]!)).toBeLessThan(7 * 60 + 20)
      expect(minuteOfDay(rounds.at(-1)!)).toBeGreaterThanOrEqual(22 * 60 + 40)
      expect(minuteOfDay(rounds.at(-1)!)).toBeLessThan(23 * 60)
    }
  })

  it('entre vueltas del mismo día pasan al menos 12 minutos, y no más de 28 salvo por una pausa o el cierre', () => {
    for (const { plan, rounds } of days.values()) {
      for (let i = 1; i < rounds.length; i++) {
        const [previous, current] = [rounds[i - 1]!, rounds[i]!]
        const gap = (current.getTime() - previous.getTime()) / MINUTE
        expect(gap).toBeGreaterThanOrEqual(12)

        const afterPause = plan.pauses.some((p) => p.end.getTime() === current.getTime())
        const isLast = i === rounds.length - 1
        if (!afterPause && !isLast) expect(gap).toBeLessThanOrEqual(28)
      }
    }
  })

  it('hay unas cuantas decenas de vueltas por día', () => {
    for (const { rounds } of days.values()) {
      expect(rounds.length).toBeGreaterThan(25)
      expect(rounds.length).toBeLessThan(75)
    }
  })

  it('las pausas cambian de un día al otro', () => {
    const starts = new Set([...days.values()].map(({ plan }) => minuteOfDay(plan.pauses[0]!.start)))
    expect(starts.size).toBeGreaterThan(20)
  })
})
