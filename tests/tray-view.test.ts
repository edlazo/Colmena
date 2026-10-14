import { describe, expect, it } from 'vitest'
import { trayView } from '../src/main/tray-view'
import type { SyncState } from '../src/shared/sync'

const at = (h: number, m = 0, day = 14) => new Date(2026, 9, day, h, m)
const waiting = (nextAt: Date, lastError: string | null = null): SyncState => ({
  status: 'waiting',
  nextAt: nextAt.toISOString(),
  lastAt: at(14, 52).toISOString(),
  lastError
})

describe('trayView', () => {
  it('normal: celda con miel y la próxima vuelta', () => {
    expect(trayView(waiting(at(15, 14)), { status: 'running' }, at(15, 2))).toEqual({
      icon: 'bandeja',
      status: 'Colmena: próxima vuelta 15:14',
      canSyncNow: true,
      brakeAction: 'stop'
    })
  })

  it('sincronizando', () => {
    expect(trayView({ status: 'running', manual: false, lastAt: null }, { status: 'running' }, at(15))).toMatchObject({
      icon: 'bandeja-sincronizando',
      canSyncNow: false
    })
  })

  it('de noche: en pausa hasta la mañana', () => {
    expect(trayView(waiting(at(7, 9, 15)), { status: 'running' }, at(23, 10))).toMatchObject({
      icon: 'bandeja-pausa',
      status: 'Colmena: en pausa por horario. Vuelve a las 07:09'
    })
  })

  it('con el freno activado: detenida con el motivo, y el menú ofrece Reanudar', () => {
    const view = trayView(waiting(at(15, 14)), { status: 'stopped', motivo: 'MIeL respondió 503.', since: at(15).toISOString(), until: null }, at(15, 5))
    expect(view).toEqual({ icon: 'bandeja-frenada', status: 'Detenida: MIeL respondió 503.', canSyncNow: false, brakeAction: 'resume' })
  })

  it('en la pausa por errores se puede detener todo', () => {
    const view = trayView(waiting(at(15, 14)), { status: 'cooling', motivo: 'Errores.', until: at(15, 40).toISOString() }, at(15, 35))
    expect(view).toMatchObject({ icon: 'bandeja-pausa', status: 'Colmena: en pausa por errores', brakeAction: 'stop' })
  })

  it('si la última vuelta falló, insignia de error', () => {
    expect(trayView(waiting(at(15, 14), 'MIeL no respondió'), { status: 'running' }, at(15))).toMatchObject({ icon: 'bandeja-error' })
  })

  it('sin sesión, el ícono normal y sin actualizar', () => {
    expect(trayView({ status: 'stopped' }, { status: 'running' }, at(15))).toEqual({
      icon: 'bandeja',
      status: 'Colmena: sin sesión iniciada',
      canSyncNow: false,
      brakeAction: 'stop'
    })
  })

  it('un motivo largo se corta para que entre', () => {
    const view = trayView(waiting(at(15, 14)), { status: 'stopped', motivo: 'x'.repeat(300), since: at(15).toISOString(), until: null }, at(15))
    expect(view.status.length).toBe(127)
  })
})
