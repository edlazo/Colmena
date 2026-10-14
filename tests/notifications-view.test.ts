import { describe, expect, it } from 'vitest'
import { alsoInWindows, groupByDay } from '../src/renderer/src/view/notifications'
import type { AppNotification } from '../src/shared/notifications'

const NOW = new Date(2026, 9, 14, 21, 30)
const n = (id: number, tipo: AppNotification['tipo'], creada: Date, leida = false): AppNotification => ({
  id,
  tipo,
  titulo: `Aviso ${id}`,
  cuerpo: '',
  enlace: null,
  creadaEl: creada.toISOString(),
  leida
})

const list = [
  n(5, 'entrega', new Date(2026, 9, 14, 20, 30)),
  n(4, 'docente', new Date(2026, 9, 14, 13, 47), true),
  n(3, 'freno', new Date(2026, 9, 13, 18, 2), true),
  n(2, 'correccion', new Date(2026, 9, 13, 16, 15)),
  n(1, 'practica', new Date(2026, 9, 12, 10, 5), true)
]

describe('groupByDay', () => {
  it('agrupa por día: hoy, ayer y la fecha', () => {
    expect(groupByDay(list, 'todas', NOW).map((g) => [g.dia, g.items.map((i) => i.id)])).toEqual([
      ['Hoy', [5, 4]],
      ['Ayer', [3, 2]],
      ['lunes 12/10', [1]]
    ])
  })

  it('filtra sin leer, entregas y docentes', () => {
    const ids = (filter: Parameters<typeof groupByDay>[1]) => groupByDay(list, filter, NOW).flatMap((g) => g.items.map((i) => i.id))
    expect(ids('sin_leer')).toEqual([5, 2])
    expect(ids('entregas')).toEqual([5])
    expect(ids('docentes')).toEqual([4, 2, 1])
  })
})

it('con la ventana al frente, solo las entregas y el freno salen también en Windows', () => {
  expect(alsoInWindows('docente', true)).toBe(false)
  expect(alsoInWindows('practica', true)).toBe(false)
  expect(alsoInWindows('entrega', true)).toBe(true)
  expect(alsoInWindows('freno', true)).toBe(true)
  expect(alsoInWindows('docente', false)).toBe(true)
})
