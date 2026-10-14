import { describe, expect, it } from 'vitest'
import { findDeadlines } from '../src/core/reminders/dates'

const SEPT_28 = new Date(2026, 8, 28, 18, 30)
const venceDe = (text: string, written = SEPT_28) => findDeadlines(text, written).map((d) => d.vence)

describe('findDeadlines', () => {
  it('encuentra la entrega con fecha y hora', () => {
    expect(findDeadlines('Hola a todos.\n\nLes recuerdo que la entrega del TP 1 es el viernes 17/10 hasta las 23:59.', SEPT_28)).toEqual([
      {
        vence: '2026-10-17T23:59',
        frase: 'Les recuerdo que la entrega del TP 1 es el viernes 17/10 hasta las 23:59.',
        plazo: true,
        prorroga: false,
        anterior: null
      }
    ])
  })

  it.each([
    ['El parcial es el 24/10 a las 18 hs.', '2026-10-24T18:00'],
    ['El parcial es el 24/10 a las 18:30.', '2026-10-24T18:30'],
    ['Fecha límite: 3/11/2026.', '2026-11-03T23:59'],
    ['El recuperatorio es el 3/11/26.', '2026-11-03T23:59'],
    ['La entrega vence el 5 de noviembre.', '2026-11-05T23:59'],
    ['El final es el 2 de diciembre de 2026 a las 9 hs.', '2026-12-02T09:00'],
    ['El examen es el 30 de setiembre.', '2026-09-30T23:59']
  ])('lee "%s"', (text, vence) => {
    expect(venceDe(text)).toEqual([vence])
  })

  it('sin año, una fecha que ya pasó hace más de un mes es del año siguiente', () => {
    expect(venceDe('El final es el 20/2.', new Date(2026, 11, 10))).toEqual(['2027-02-20T23:59'])
    expect(venceDe('La entrega era el 5/12.', new Date(2026, 11, 10))).toEqual(['2026-12-05T23:59'])
  })

  it('ignora las frases con fecha que no hablan de entregas ni exámenes', () => {
    expect(venceDe('El martes 13/10 hay paro docente.\nNos conectamos por Teams.')).toEqual([])
  })

  it('ignora fechas imposibles', () => {
    expect(venceDe('La entrega es el 31/2.')).toEqual([])
    expect(venceDe('La entrega es el 45/10.')).toEqual([])
  })

  it('detecta una prórroga y se queda con la fecha nueva', () => {
    expect(findDeadlines('Hay prórroga: el TP pasa del 17/10 al 24/10.', SEPT_28)).toEqual([
      {
        vence: '2026-10-24T23:59',
        frase: 'Hay prórroga: el TP pasa del 17/10 al 24/10.',
        plazo: true,
        prorroga: true,
        anterior: '2026-10-17'
      }
    ])
  })

  it('una prórroga con una sola fecha no dice cuál era la anterior', () => {
    expect(findDeadlines('Se extiende la entrega hasta el 24/10.', SEPT_28)[0]).toMatchObject({
      vence: '2026-10-24T23:59',
      prorroga: true,
      anterior: null
    })
  })

  it('una frase por plazo, aunque el texto tenga varios', () => {
    expect(venceDe('La entrega del TP 1 es el 17/10. El parcial es el 24/10.')).toEqual([
      '2026-10-17T23:59',
      '2026-10-24T23:59'
    ])
  })
})
