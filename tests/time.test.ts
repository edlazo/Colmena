import { describe, expect, it } from 'vitest'
import { countdown, dayAndTime, greeting, hexCountdown, longDate, seenAt, shortDate, today, urgency } from '../src/renderer/src/view/time'

/** Miércoles 14/10/2026, 15:02. */
const NOW = new Date(2026, 9, 14, 15, 2)

describe('countdown', () => {
  it.each([
    ['2026-10-14T15:22', 'en 20 min'],
    ['2026-10-14T23:30', 'hoy 23:30'],
    ['2026-10-15T08:00', 'mañana 08:00'],
    ['2026-10-16T23:59', 'en 2 días'],
    ['2026-10-24T20:00', 'en 10 días'],
    ['2026-10-14T10:00', 'venció']
  ])('%s → %s', (vence, texto) => {
    expect(countdown(vence, NOW)).toBe(texto)
  })
})

describe('urgency', () => {
  it('menos de un día es peligro, hasta tres días es atención', () => {
    expect(urgency('2026-10-14T23:30', NOW)).toBe('danger')
    expect(urgency('2026-10-16T23:59', NOW)).toBe('warn')
    expect(urgency('2026-10-20T08:00', NOW)).toBe('neutral')
    expect(urgency('2026-10-13T08:00', NOW)).toBe('past')
  })
})

describe('hexCountdown', () => {
  it('horas el mismo día, días si falta más', () => {
    expect(hexCountdown('2026-10-14T23:30', NOW)).toEqual({ big: '8 h', small: 'hoy 23:30' })
    expect(hexCountdown('2026-10-14T15:22', NOW)).toEqual({ big: '20 min', small: 'hoy 15:22' })
    expect(hexCountdown('2026-10-16T23:59', NOW)).toEqual({ big: '2 días', small: 'vie 16/10' })
    expect(hexCountdown('2026-10-15T08:00', NOW)).toEqual({ big: '16 h', small: 'mañana 08:00' })
  })
})

it('dayAndTime: hoy, mañana o el día de la semana', () => {
  expect(dayAndTime('2026-10-14T23:30', NOW)).toEqual({ dia: 'Hoy', hora: '23:30' })
  expect(dayAndTime('2026-10-15T08:00', NOW)).toEqual({ dia: 'Mañana', hora: '08:00' })
  expect(dayAndTime('2026-10-16T23:59', NOW)).toEqual({ dia: 'Vie 16', hora: '23:59' })
})

it('fechas largas y cortas', () => {
  expect(longDate('2026-10-24T20:00')).toBe('sábado 24/10 a las 20:00')
  expect(shortDate('2026-10-16T23:59')).toBe('vie 16/10 23:59')
  expect(today(NOW)).toBe('Miércoles 14 de octubre')
})

it('saludo según la hora', () => {
  expect(greeting(new Date(2026, 9, 14, 9))).toBe('Buenos días')
  expect(greeting(NOW)).toBe('Buenas tardes')
  expect(greeting(new Date(2026, 9, 14, 23, 10))).toBe('Buenas noches')
})

it('seenAt: la hora si fue hoy, "ayer" o la fecha', () => {
  expect(seenAt(new Date(2026, 9, 14, 13, 47).toISOString(), NOW)).toBe('13:47')
  expect(seenAt(new Date(2026, 9, 13, 23, 58).toISOString(), NOW)).toBe('ayer 23:58')
  expect(seenAt(new Date(2026, 9, 12, 10, 5).toISOString(), NOW)).toBe('lun 12/10')
})
