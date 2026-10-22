import { describe, expect, it } from 'vitest'
import { accountInitial, connectedLine, expiredLine } from '../src/renderer/src/view/calendar'

const EMAIL = 'lucia.fernandez@ejemplo.com'

describe('los renglones de la sección', () => {
  const now = new Date(2026, 9, 21, 15, 40)

  it('dice cuántas entregas hay y cuándo se actualizó, o desde cuándo no se puede', () => {
    const connected = { status: 'connected', email: EMAIL, eventos: 4, error: null } as const
    expect(connectedLine({ ...connected, syncedAt: new Date(2026, 9, 21, 15, 2).toISOString() }, now)).toBe(
      '4 entregas en el calendario “Colmena”. Actualizado hoy a las 15:02.'
    )
    expect(connectedLine({ ...connected, eventos: 1, syncedAt: new Date(2026, 9, 20, 9, 5).toISOString() }, now)).toBe(
      '1 entrega en el calendario “Colmena”. Actualizado ayer a las 09:05.'
    )
    expect(connectedLine({ ...connected, syncedAt: null }, now)).toMatch(/Cargando/)
    expect(expiredLine(new Date(2026, 9, 19, 9, 12).toISOString(), now)).toBe('No se pudo actualizar desde el lunes 19/10 a las 09:12.')
    expect(expiredLine(null, now)).toBeNull()
    expect(accountInitial(EMAIL)).toBe('L')
    expect(accountInitial(null)).toBe('G')
  })
})
