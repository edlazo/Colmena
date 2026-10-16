import { describe, expect, it } from 'vitest'
import { byFilter, canDeliver, canMarkDelivered, deliverIsMain, canRestore, deliveredAction, FILTERS, reminderLine, remaining, statusNote } from '../src/renderer/src/view/reminders'
import type { Recordatorio } from '../src/shared/reminders'

const NOW = new Date(2026, 9, 14, 15, 2)

const reminder = (over: Partial<Recordatorio> = {}): Recordatorio => ({
  id: 1,
  titulo: 'TPO N°2: Relaciones',
  materia: 'Matemática Discreta',
  vence: '2026-10-15T23:30',
  estado: 'confirmado',
  origen: 'miel',
  formato: null,
  notas: null,
  comisionId: '1001',
  practica: null,
  practicaId: null,
  grupal: false,
  entregadaEl: null,
  propuesta: null,
  fuente: null,
  ...over
})

describe('lista', () => {
  it('los filtros son Todos y cada estado, en el orden de la lista', () => {
    expect(FILTERS.map((f) => f.label)).toEqual(['Todos', 'Por verificar', 'Confirmado', 'Vencido', 'Entregado', 'Descartado'])
    const list = [reminder({ id: 1 }), reminder({ id: 2, estado: 'vencido' })]
    expect(byFilter(list, 'todos')).toHaveLength(2)
    expect(byFilter(list, 'vencido').map((r) => r.id)).toEqual([2])
  })

  it('la línea de debajo: materia, fecha y formato si lo hay', () => {
    expect(reminderLine(reminder())).toBe('Matemática Discreta · 15/10 23:30')
    expect(reminderLine(reminder({ materia: null, formato: 'PDF' }))).toBe('Sin materia · 15/10 23:30 · PDF')
  })

  it('"Lo entregó otro compañero" en los grupales abiertos o vencidos', () => {
    const grupal = { grupal: true, practica: 'CAJA BLANCA' }
    expect(canMarkDelivered(reminder(grupal))).toBe(true)
    expect(canMarkDelivered(reminder({ ...grupal, estado: 'vencido' }))).toBe(true)
    expect(canMarkDelivered(reminder({ ...grupal, estado: 'entregado' }))).toBe(false)
    expect(deliveredAction(reminder(grupal)).label).toBe('Lo entregó otro compañero')
  })

  it('"Ya lo entregué" en los que no tienen práctica: MIeL no puede mostrar su entrega', () => {
    expect(canMarkDelivered(reminder({ origen: 'manual' }))).toBe(true)
    expect(canMarkDelivered(reminder({ estado: 'vencido' }))).toBe(true)
    expect(canMarkDelivered(reminder({ estado: 'por_verificar' }))).toBe(false)
    expect(deliveredAction(reminder()).label).toBe('Ya lo entregué')
  })

  it('"Volver a activar" en los descartados y en los entregados a mano, por si fue sin querer', () => {
    expect(canRestore(reminder({ estado: 'descartado' }))).toBe(true)
    expect(canRestore(reminder({ estado: 'entregado' }))).toBe(true)
    expect(canRestore(reminder({ estado: 'entregado', grupal: true, practica: 'CAJA BLANCA' }))).toBe(true)
    expect(canRestore(reminder({ estado: 'entregado', practica: 'TP 1' }))).toBe(false)
    expect(canRestore(reminder())).toBe(false)
  })

  it('una práctica individual se da por entregada sola, cuando MIeL muestra la entrega', () => {
    expect(canMarkDelivered(reminder({ practica: 'TP 1' }))).toBe(false)
  })

  it('"Entregar" en los enlazados a una práctica, aunque ya tengan una entrega', () => {
    expect(canDeliver(reminder({ practica: 'TP 1', practicaId: '90001' }))).toBe(true)
    expect(canDeliver(reminder({ practica: 'TP 1', practicaId: '90001', estado: 'entregado' }))).toBe(true)
    expect(canDeliver(reminder({ practica: 'TP 1', practicaId: '90001', estado: 'descartado' }))).toBe(false)
    expect(canDeliver(reminder())).toBe(false)
  })

  it('"Entregar" no es la acción principal si falta confirmarlo o ya hay una entrega', () => {
    expect(deliverIsMain(reminder({ practica: 'TP 1' }))).toBe(true)
    expect(deliverIsMain(reminder({ practica: 'TP 1', estado: 'por_verificar' }))).toBe(false)
    expect(deliverIsMain(reminder({ practica: 'TP 1', estado: 'entregado' }))).toBe(false)
    expect(deliverIsMain(reminder({ practica: 'TP 1', entregadaEl: '2026-09-29T18:00:00' }))).toBe(false)
  })
})

describe('detalle', () => {
  it('cuánto falta o hace cuánto cerró', () => {
    expect(remaining('2026-10-14T23:30', NOW)).toBe('Vence hoy')
    expect(remaining('2026-10-15T23:30', NOW)).toBe('Falta 1 día')
    expect(remaining('2026-10-23T20:00', NOW)).toBe('Faltan 9 días')
    expect(remaining('2026-10-14T09:00', NOW)).toBe('Cerró hoy')
    expect(remaining('2026-10-13T23:59', NOW)).toBe('Cerró ayer')
    expect(remaining('2026-10-01T18:00', NOW)).toBe('Cerró hace 13 días')
  })

  it('qué significa cada estado para los avisos', () => {
    expect(statusNote(reminder({ estado: 'por_verificar' }))).toBe('Colmena encontró esta fecha y todavía no te va a avisar.')
    expect(statusNote(reminder({ estado: 'entregado', entregadaEl: '2026-09-29T21:14:00' }))).toBe('Se entregó el 29/09 a las 21:14. Ya no te avisa.')
    expect(statusNote(reminder({ estado: 'entregado', entregadaEl: '2026-09-29' }))).toBe('Entregado. Ya no te avisa.')
    expect(statusNote(reminder({ estado: 'vencido', practica: 'Cuestionario' }))).toBe('Cerró sin ninguna entrega registrada en MIeL.')
    expect(statusNote(reminder({ estado: 'vencido' }))).toBe('Ya pasó la fecha.')
  })
})
