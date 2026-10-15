import { describe, expect, it } from 'vitest'
import { canCheck, updateLine } from '../src/renderer/src/view/updates'

const NOW = new Date(2026, 9, 15, 18, 0)

describe('actualizaciones en Cuenta', () => {
  it('dice en qué anda la búsqueda', () => {
    expect(updateLine({ status: 'disabled', current: '0.2.0' }, NOW)).toBe('Las actualizaciones funcionan en la app instalada.')
    expect(updateLine({ status: 'idle', current: '0.2.0', checkedAt: new Date(2026, 9, 15, 9, 5).toISOString() }, NOW)).toBe(
      'Tenés la última versión. Se buscó por última vez: 09:05.'
    )
    expect(updateLine({ status: 'downloading', current: '0.2.0', latest: '0.3.0', percent: 42 }, NOW)).toBe('Bajando la versión 0.3.0: 42 %.')
    expect(updateLine({ status: 'ready', current: '0.2.0', latest: '0.3.0' }, NOW)).toContain('La versión 0.3.0 está lista')
    expect(updateLine({ status: 'error', current: '0.2.0', checkedAt: null, error: 'Sin conexión' }, NOW)).toBe(
      'No se pudo buscar una versión nueva. Se vuelve a intentar más tarde.'
    )
  })

  it('"Buscar actualizaciones" solo sin otra búsqueda, descarga ni versión lista', () => {
    expect(canCheck({ status: 'idle', current: '0.2.0', checkedAt: null })).toBe(true)
    expect(canCheck({ status: 'error', current: '0.2.0', checkedAt: null, error: 'x' })).toBe(true)
    expect(canCheck({ status: 'checking', current: '0.2.0' })).toBe(false)
    expect(canCheck({ status: 'ready', current: '0.2.0', latest: '0.3.0' })).toBe(false)
  })
})
