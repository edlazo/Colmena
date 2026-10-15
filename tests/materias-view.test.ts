import { describe, expect, it } from 'vitest'
import { calendar, counting, grupo, inOrder, personName, postedAt, practicaLine, practicaStatus } from '../src/renderer/src/view/materias'
import type { PasoDePractica, PracticaDeMateria } from '../src/shared/materias'

const NOW = new Date(2026, 9, 14, 15, 2)

const practica = (over: Partial<PracticaDeMateria> = {}): PracticaDeMateria => ({
  id: '90001',
  nombre: 'CAJA BLANCA',
  unidad: 'Unidad 3',
  tipo: 'Obligatoria',
  vencimiento: '2026-10-16T23:59:00',
  entrega: null,
  correccion: null,
  estado: null,
  nota: null,
  historial: [],
  enlace: '/portafolio/entregas/comision/1001/id/90001',
  ...over
})

const entrega = (fecha: string, grupo: string | null): PasoDePractica => ({ tipo: 'entrega', fecha, numero: 1, archivo: null, grupo, mensaje: null })
const correccion = (fecha: string): PasoDePractica => ({ tipo: 'correccion', fecha, estado: 'VISTO', nota: null, observaciones: null, corrector: null })

describe('practicaStatus', () => {
  it('la nota manda sobre todo lo demás', () => {
    expect(practicaStatus(practica({ estado: 'APROBADO', nota: '8', entrega: '2026-10-01T20:00:00' }), NOW)).toEqual({
      tone: 'ok',
      icon: 'check_circle',
      label: 'Aprobado, nota 8'
    })
  })

  it('sin nota, el estado de la corrección, sin mayúsculas', () => {
    expect(practicaStatus(practica({ estado: 'A CORREGIR' }), NOW).label).toBe('A corregir')
  })

  it('entregada sin corregir, con la fecha', () => {
    expect(practicaStatus(practica({ entrega: '2026-09-29T15:13:00' }), NOW).label).toBe('Entregada el 29/09')
  })

  it('vencida solo si ya cerró y no se entregó', () => {
    expect(practicaStatus(practica({ vencimiento: '2026-09-28T23:59:00' }), NOW).label).toBe('Vencida')
    expect(practicaStatus(practica(), NOW).label).toBe('Sin entregar')
  })

  it('con un cierre que no es una fecha no la da por vencida', () => {
    expect(practicaStatus(practica({ vencimiento: 'A definir' }), NOW).label).toBe('Sin entregar')
  })
})

describe('practicaLine y counting', () => {
  it('dice cuándo vence o cuándo cerró', () => {
    expect(practicaLine(practica(), NOW)).toBe('Unidad 3. Obligatoria. Vence el viernes 16/10 a las 23:59')
    expect(practicaLine(practica({ vencimiento: '2026-09-28T23:59:00' }), NOW)).toBe('Unidad 3. Obligatoria. Cerró el lunes 28/09 a las 23:59')
    expect(practicaLine(practica({ vencimiento: null }), NOW)).toBe('Unidad 3. Obligatoria. Sin fecha de cierre')
    expect(practicaLine(practica({ vencimiento: 'A definir' }), NOW)).toBe('Unidad 3. Obligatoria. Cierre: A definir')
  })

  it('lleva cuenta regresiva mientras esté abierta, aunque ya tenga una entrega', () => {
    expect(counting(practica({ entrega: '2026-09-29T15:13:00' }), NOW)).toBe(true)
    expect(counting(practica({ vencimiento: '2026-09-28T23:59:00' }), NOW)).toBe(false)
    expect(counting(practica({ vencimiento: null }), NOW)).toBe(false)
  })
})

describe('historial', () => {
  it('se muestra en el orden en que pasó y toma el grupo de la última entrega que lo diga', () => {
    const historial = [correccion('2026-10-02T10:00:00'), entrega('2026-10-01T09:00:00', null), entrega('2026-09-29T15:13:00', 'Grupo 05')]
    expect(inOrder(historial).map((p) => p.fecha)).toEqual(['2026-09-29T15:13:00', '2026-10-01T09:00:00', '2026-10-02T10:00:00'])
    expect(historial[0]!.tipo).toBe('correccion')
    expect(grupo(historial)).toBe('Grupo 05')
    expect(grupo([])).toBeNull()
  })
})

describe('textos', () => {
  it('da vuelta los nombres de MIeL', () => {
    expect(personName('RÍOS, PAULA')).toBe('Paula Ríos')
    expect(personName('DE LA CRUZ, ANA MARÍA')).toBe('Ana María De La Cruz')
    expect(personName('Paula Ríos')).toBe('Paula Ríos')
  })

  it('cuándo llegó algo, con hoy y ayer', () => {
    expect(postedAt('2026-10-14T11:05:00', NOW)).toBe('Hoy 11:05')
    expect(postedAt('2026-10-13T23:58:00', NOW)).toBe('Ayer 23:58')
    expect(postedAt('2026-10-08T09:00:00', NOW)).toBe('Jue 08/10')
  })
})

describe('calendar', () => {
  it('junta eventos y recordatorios por fecha', () => {
    const items = calendar(
      [{ fecha: '2026-11-04', nombre: 'Primer parcial', lugar: 'Aula 214', horario: '19:00 a 21:00' }],
      [{ id: 1, titulo: 'CAJA BLANCA', vence: '2026-10-16T23:59', estado: 'confirmado' }]
    )
    expect(items.map((i) => i.titulo)).toEqual(['CAJA BLANCA', 'Primer parcial'])
    expect(items[1]).toEqual({ tipo: 'evento', fecha: '2026-11-04', titulo: 'Primer parcial', detalle: 'Aula 214. 19:00 a 21:00' })
  })
})
