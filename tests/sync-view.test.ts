import { describe, expect, it } from 'vitest'
import { syncView } from '../src/renderer/src/view/syncView'
import type { BrakeState } from '../src/shared/brake'
import type { SyncState } from '../src/shared/sync'

const at = (h: number, m = 0) => new Date(2026, 9, 14, h, m)
const iso = (h: number, m = 0, day = 14) => new Date(2026, 9, day, h, m).toISOString()

const waiting = (over: Partial<Extract<SyncState, { status: 'waiting' }>> = {}): SyncState => ({
  status: 'waiting',
  nextAt: iso(15, 14),
  lastAt: iso(14, 52),
  lastError: null,
  ...over
})

const running: BrakeState = { status: 'running' }

describe('syncView', () => {
  it('sin sesión no muestra la tarjeta', () => {
    expect(syncView({ status: 'stopped' }, running, at(15))).toBeNull()
    expect(syncView(null, running, at(15))).toBeNull()
  })

  it('de día, esperando: activa, con la última y la próxima vuelta', () => {
    expect(syncView(waiting(), running, at(15, 2))).toMatchObject({
      tone: 'ok',
      title: 'Sincronización activa',
      last: '14:52',
      next: '15:14',
      canSyncNow: false
    })
  })

  it('de noche: en pausa por horario, y dice cuándo vuelve', () => {
    const view = syncView(waiting({ nextAt: iso(7, 9, 15), lastAt: iso(22, 51) }), running, at(23, 10))

    expect(view).toMatchObject({ tone: 'paused', icon: 'bedtime', title: 'En pausa por horario', detail: 'Vuelve a las 07:09' })
    expect(view?.canSyncNow).toBe(false)
  })

  it('con el freno activado: detenida', () => {
    const brake: BrakeState = { status: 'stopped', motivo: 'MIeL respondió 503.', since: iso(15), until: null }

    expect(syncView(waiting(), brake, at(15, 5))).toMatchObject({
      tone: 'stopped',
      title: 'Sincronización detenida',
      canSyncNow: false
    })
  })

  it('en la pausa por errores lo dice', () => {
    const brake: BrakeState = { status: 'cooling', motivo: 'Hubo 3 errores seguidos.', until: iso(15, 40) }

    expect(syncView(waiting(), brake, at(15, 35))).toMatchObject({ tone: 'paused', title: 'En pausa por errores', canSyncNow: false })
  })

  it('"Sincronizar ahora" solo en la copia de desarrollo que sincroniza con el botón', () => {
    expect(syncView({ status: 'manualOnly', lastAt: null, lastError: null }, running, at(15))).toMatchObject({ canSyncNow: true })
  })

  it('si la última vuelta falló, lo dice y deja el motivo', () => {
    expect(syncView(waiting({ lastError: 'MIeL no respondió' }), running, at(15))).toMatchObject({
      tone: 'error',
      title: 'La última vuelta falló',
      error: 'MIeL no respondió'
    })
  })

  it('durante una vuelta no se puede pedir otra', () => {
    expect(syncView({ status: 'running', manual: true, lastAt: null }, running, at(15))).toMatchObject({
      tone: 'running',
      last: 'todavía no hubo',
      canSyncNow: false
    })
  })
})
