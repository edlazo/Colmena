import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SyncSchedule } from '../src/core/sync/schedule'
import { IncompleteRoundError } from '../src/core/sync/round'
import { SyncLoop, type SyncHistory } from '../src/core/sync/sync-loop'
import type { SyncState } from '../src/shared/sync'

const SECOND = 1_000
const MINUTE = 60 * SECOND

const at = (hour: number, minute = 0, second = 0, day = 14) => new Date(2026, 9, day, hour, minute, second)

class MemoryHistory implements SyncHistory {
  last: Date | null = null
  fails = false

  lastRoundAt(): Date | null {
    return this.last
  }

  async recordRound(when: Date): Promise<void> {
    if (this.fails) throw new Error('no se pudo guardar')
    this.last = when
  }
}

/**
 * Azar clavado en la mitad: 9 segundos de espera al abrir, intervalo de 20 minutos,
 * primera vuelta 07:10, última 22:50 y pausa de 13:00 a 13:45.
 */
function setup(now: Date, lastRound: Date | null = null, automatic = true) {
  vi.setSystemTime(now)
  const history = new MemoryHistory()
  history.last = lastRound
  const rounds: { at: Date; signal: AbortSignal }[] = []
  let behavior: () => Promise<void> = async () => {}
  const loop = new SyncLoop({
    schedule: new SyncSchedule(() => 0.5),
    history,
    automatic,
    round: (signal) => {
      rounds.push({ at: new Date(), signal })
      return behavior()
    }
  })
  const states: SyncState[] = []
  loop.onChange((s) => states.push(s))
  return { loop, history, rounds, states, setRound: (fn: () => Promise<void>) => (behavior = fn) }
}

const waitingUntil = (state: SyncState) => (state.status === 'waiting' ? new Date(state.nextAt) : null)

beforeEach(() => {
  vi.useFakeTimers()
})

afterEach(() => {
  vi.useRealTimers()
})

describe('vueltas automáticas', () => {
  it('al empezar de día sincroniza a los pocos segundos y después cada intervalo', async () => {
    const { loop, rounds, history } = setup(at(10))

    loop.start()
    expect(waitingUntil(loop.getState())).toEqual(at(10, 0, 9))

    await vi.advanceTimersByTimeAsync(9 * SECOND)
    expect(rounds).toHaveLength(1)
    expect(history.last).toEqual(at(10, 0, 9))
    expect(waitingUntil(loop.getState())).toEqual(at(10, 20, 9))

    await vi.advanceTimersByTimeAsync(20 * MINUTE)
    expect(rounds).toHaveLength(2)
  })

  it('avisa cada cambio de estado', async () => {
    const { loop, states } = setup(at(10))

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(states.map((s) => s.status)).toEqual(['waiting', 'running', 'waiting'])
    expect(states[1]).toEqual({ status: 'running', manual: false, lastAt: null })
    expect(states[2]).toMatchObject({ lastAt: at(10, 0, 9).toISOString(), lastError: null })
  })

  it('de noche no sincroniza hasta la primera vuelta de la mañana', async () => {
    const { loop, rounds } = setup(at(2))

    loop.start()
    expect(waitingUntil(loop.getState())).toEqual(at(7, 10))

    await vi.advanceTimersByTimeAsync(5 * 60 * MINUTE + 9 * MINUTE)
    expect(rounds).toHaveLength(0)
    await vi.advanceTimersByTimeAsync(MINUTE)
    expect(rounds).toHaveLength(1)
  })

  it('si al abrir la última vuelta fue hace muy poco, no la repite', async () => {
    const { loop, rounds } = setup(at(10), at(9, 55))

    loop.start()
    expect(waitingUntil(loop.getState())).toEqual(at(10, 15))

    await vi.advanceTimersByTimeAsync(14 * MINUTE)
    expect(rounds).toHaveLength(0)
  })

  it('la vuelta de apertura corre aunque sea hora de pausa; las siguientes esperan', async () => {
    const { loop, rounds } = setup(at(13, 10))

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(rounds).toHaveLength(1)
    expect(waitingUntil(loop.getState())).toEqual(at(13, 45))
  })

  it('si el aviso llega cuando ya es de noche, no sincroniza y espera a la mañana', async () => {
    const { loop, rounds } = setup(at(22, 59, 55))

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(rounds).toHaveLength(0)
    expect(waitingUntil(loop.getState())).toEqual(at(7, 10, 0, 15))
  })

  it('una vuelta que falla deja el motivo y no frena las siguientes', async () => {
    const { loop, rounds, setRound } = setup(at(10))
    setRound(async () => {
      throw new Error('MIeL no respondió')
    })

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)
    expect(loop.getState()).toMatchObject({ status: 'waiting', lastError: 'MIeL no respondió' })

    setRound(async () => {})
    await vi.advanceTimersByTimeAsync(20 * MINUTE)
    expect(rounds).toHaveLength(2)
    expect(loop.getState()).toMatchObject({ status: 'waiting', lastError: null })
  })

  it('una vuelta que falla entera no cuenta como sincronización: al reabrir se reintenta enseguida', async () => {
    const { loop, history, setRound } = setup(at(10), at(9))
    setRound(async () => {
      throw new Error('MIeL no respondió')
    })

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(history.last).toEqual(at(9))
    expect(loop.getState()).toMatchObject({ lastAt: at(9).toISOString(), lastError: 'MIeL no respondió' })
  })

  it('una vuelta a la que le falló una sección sí cuenta, y muestra cuál falló', async () => {
    const { loop, history, setRound } = setup(at(10))
    const summary = { paginas: 3, novedades: 0, completa: false }
    setRound(async () => {
      throw new IncompleteRoundError(['foro de Álgebra (la página cambió)'], summary)
    })

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(history.last).toEqual(at(10, 0, 9))
    expect(loop.getState()).toMatchObject({
      lastAt: at(10, 0, 9).toISOString(),
      lastError: 'No se pudo leer una sección: foro de Álgebra (la página cambió)'
    })
  })

  it('si no se puede anotar la vuelta, lo informa y sigue', async () => {
    const { loop, history } = setup(at(10))
    history.fails = true

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(loop.getState()).toMatchObject({ status: 'waiting', lastError: 'no se pudo guardar' })
  })
})

describe('vuelta manual', () => {
  it('corre en el momento, también de noche, y después vuelve al horario', async () => {
    const { loop, rounds, states } = setup(at(2))
    loop.start()

    const state = await loop.syncNow()

    expect(rounds).toHaveLength(1)
    expect(states).toContainEqual({ status: 'running', manual: true, lastAt: null })
    expect(waitingUntil(state)).toEqual(at(7, 10))
  })

  it('no arranca otra vuelta si ya hay una en curso', async () => {
    const { loop, rounds, setRound } = setup(at(10))
    let finish = () => {}
    setRound(() => new Promise<void>((resolve) => (finish = resolve)))
    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    const manual = loop.syncNow()
    finish()
    await manual

    expect(rounds).toHaveLength(1)
  })

  it('sin sesión iniciada no hace nada', async () => {
    const { loop, rounds } = setup(at(10))

    expect(await loop.syncNow()).toEqual({ status: 'stopped' })
    expect(rounds).toHaveLength(0)
  })
})

describe('stop', () => {
  it('cancela la espera', async () => {
    const { loop, rounds } = setup(at(10))
    loop.start()

    loop.stop()
    await vi.advanceTimersByTimeAsync(60 * MINUTE)

    expect(loop.getState()).toEqual({ status: 'stopped' })
    expect(rounds).toHaveLength(0)
  })

  it('corta la vuelta en curso, sin anotarla ni programar otra', async () => {
    const { loop, rounds, history, setRound } = setup(at(10))
    let finish = () => {}
    setRound(() => new Promise<void>((resolve) => (finish = resolve)))
    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    loop.stop()
    expect(rounds[0]?.signal.aborted).toBe(true)
    finish()
    await vi.advanceTimersByTimeAsync(60 * MINUTE)

    expect(loop.getState()).toEqual({ status: 'stopped' })
    expect(history.last).toBeNull()
    expect(rounds).toHaveLength(1)
  })

  it('devuelve la vuelta en curso: se cumple recién cuando esa vuelta terminó', async () => {
    const { loop, setRound } = setup(at(10))
    let finish = () => {}
    setRound(() => new Promise<void>((resolve) => (finish = resolve)))
    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    let stopped = false
    const stopping = loop.stop().then(() => (stopped = true))
    await vi.advanceTimersByTimeAsync(0)
    expect(stopped).toBe(false)

    finish()
    await stopping
    expect(stopped).toBe(true)
  })

  it('sin vuelta en curso se cumple enseguida', async () => {
    const { loop } = setup(at(10))
    loop.start()

    await expect(loop.stop()).resolves.toBeUndefined()
  })

  it('se puede volver a empezar', async () => {
    const { loop, rounds } = setup(at(10))
    loop.start()
    loop.stop()

    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    expect(rounds).toHaveLength(1)
  })
})

describe('refresh', () => {
  it('al volver de una suspensión larga sincroniza enseguida si es de día', async () => {
    const { loop, rounds } = setup(at(10))
    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    vi.setSystemTime(at(15))
    loop.refresh()

    expect(waitingUntil(loop.getState())).toEqual(at(15, 0, 9))
    await vi.advanceTimersByTimeAsync(9 * SECOND)
    expect(rounds).toHaveLength(2)
  })

  it('al volver de noche espera a la mañana', async () => {
    const { loop } = setup(at(22))
    loop.start()
    await vi.advanceTimersByTimeAsync(9 * SECOND)

    vi.setSystemTime(at(3, 0, 0, 15))
    loop.refresh()

    expect(waitingUntil(loop.getState())).toEqual(at(7, 10, 0, 15))
  })
})

describe('sincronización automática apagada', () => {
  it('no programa vueltas: queda esperando el botón', async () => {
    const { loop, rounds } = setup(at(10), null, false)

    loop.start()
    await vi.advanceTimersByTimeAsync(24 * 60 * MINUTE)

    expect(loop.getState()).toEqual({ status: 'manualOnly', lastAt: null, lastError: null })
    expect(rounds).toHaveLength(0)
  })

  it('la vuelta manual corre igual y después vuelve a esperar el botón', async () => {
    const { loop, rounds } = setup(at(2), null, false)
    loop.start()

    const state = await loop.syncNow()
    await vi.advanceTimersByTimeAsync(12 * 60 * MINUTE)

    expect(rounds).toHaveLength(1)
    expect(state).toEqual({ status: 'manualOnly', lastAt: at(2).toISOString(), lastError: null })
  })

  it('al volver de una suspensión no sincroniza', async () => {
    const { loop, rounds } = setup(at(10), null, false)
    loop.start()

    vi.setSystemTime(at(15))
    loop.refresh()
    await vi.advanceTimersByTimeAsync(60 * MINUTE)

    expect(rounds).toHaveLength(0)
    expect(loop.getState().status).toBe('manualOnly')
  })
})
