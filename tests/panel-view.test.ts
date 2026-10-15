import { describe, expect, it } from 'vitest'
import { highlightDates, nextDelivery, panelSummary, sourceLabel, whileClosedList, whileClosedVerb } from '../src/renderer/src/view/panel'
import type { PanelData, UpcomingDelivery } from '../src/shared/panel'

const NOW = new Date(2026, 9, 14, 15, 2)

const delivery = (id: number, vence: string, estado: UpcomingDelivery['estado'] = 'confirmado'): UpcomingDelivery => ({
  id,
  titulo: `TP ${id}`,
  materia: 'Matemática Discreta',
  vence,
  estado,
  formato: null,
  entregadaEl: null,
  enlace: null
})

const data = (over: Partial<PanelData> = {}): PanelData => ({
  proximas: [],
  porVerificar: [],
  prorrogas: [],
  novedades: [],
  mientrasCerrada: null,
  ...over
})

describe('panelSummary', () => {
  it('cuenta las entregas de hoy y lo que hay para revisar', () => {
    const d = data({
      proximas: [delivery(1, '2026-10-14T23:30'), delivery(2, '2026-10-16T23:59')],
      porVerificar: [{ id: 3, titulo: 'TP 3', materia: null, vence: '2026-10-24T20:00', fuente: null }],
      prorrogas: [{ id: 2, titulo: 'TP 2', materia: null, vence: '2026-10-16T23:59', propuesta: '2026-10-21T23:59', frase: null }]
    })

    expect(panelSummary(d, NOW)).toBe('Tenés una entrega hoy y 2 recordatorios para revisar.')
  })

  it('sin nada para hoy ni para revisar', () => {
    expect(panelSummary(data({ proximas: [delivery(1, '2026-10-20T08:00')] }), NOW)).toBe('No tenés entregas hoy.')
    expect(panelSummary(data(), NOW)).toBe('No tenés entregas próximas.')
  })

  it('una entrega de hoy ya entregada no cuenta', () => {
    expect(panelSummary(data({ proximas: [delivery(1, '2026-10-14T23:30', 'entregado')] }), NOW)).toBe('No tenés entregas hoy.')
  })
})

it('nextDelivery saltea lo ya entregado', () => {
  const d = data({ proximas: [delivery(1, '2026-10-14T23:30', 'entregado'), delivery(2, '2026-10-16T23:59')] })
  expect(nextDelivery(d)?.id).toBe(2)
  expect(nextDelivery(data())).toBeNull()
})

it('whileClosedList junta lo que llegó con comas y una "y"', () => {
  expect(whileClosedList({ desde: '', mensajes: 3, publicaciones: 2, practicas: 1, correcciones: 1 })).toBe(
    '3 mensajes, 2 publicaciones en foros, 1 práctica nueva y 1 corrección'
  )
  expect(whileClosedList({ desde: '', mensajes: 1, publicaciones: 0, practicas: 0, correcciones: 0 })).toBe('1 mensaje')
})

it('whileClosedVerb concuerda con lo que llegó: "llegó 1 mensaje", "llegaron 2"', () => {
  expect(whileClosedVerb({ desde: '', mensajes: 1, publicaciones: 0, practicas: 0, correcciones: 0 })).toBe('llegó')
  expect(whileClosedVerb({ desde: '', mensajes: 2, publicaciones: 0, practicas: 0, correcciones: 0 })).toBe('llegaron')
  expect(whileClosedVerb({ desde: '', mensajes: 1, publicaciones: 0, practicas: 0, correcciones: 1 })).toBe('llegaron')
})

it('sourceLabel dice de dónde salió', () => {
  expect(sourceLabel({ tipo: 'mensaje', frase: '', enlace: '', autor: 'Quiroga, Mariana', fecha: null })).toBe(
    'En un mensaje de Quiroga, Mariana'
  )
  expect(sourceLabel({ tipo: 'evento', frase: '', enlace: '', autor: null, fecha: null })).toBe('En el calendario de MIeL')
  expect(sourceLabel(null)).toBe('Detectado en MIeL')
})

describe('highlightDates', () => {
  const marked = (text: string) => highlightDates(text).filter((p) => p.mark).map((p) => p.text)

  it('resalta la fecha con el día y la hora', () => {
    expect(marked('El TP 3 se entrega hasta el viernes 24/10 a las 20:00 por la plataforma.')).toEqual(['viernes 24/10 a las 20:00'])
    expect(marked('La entrega es el 17 de octubre.')).toEqual(['17 de octubre'])
    expect(marked('Pasa del 16/10 al 21/10/2026.')).toEqual(['16/10', '21/10/2026'])
  })

  it('reconstruye el texto completo', () => {
    const text = 'Se extiende hasta el martes 21/10, mismo horario.'
    expect(highlightDates(text).map((p) => p.text).join('')).toBe(text)
  })

  it('sin fechas, un solo tramo sin resaltar', () => {
    expect(highlightDates('Traigan sus dudas.')).toEqual([{ text: 'Traigan sus dudas.', mark: false }])
  })
})
