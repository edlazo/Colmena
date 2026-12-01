import { describe, expect, it } from 'vitest'
import { calendar, counting, docente, grupo, hasDelivery, inOrder, personName, postedAt, practicaLine, practicaFormato, practicaStatus, URGENCY_TONE } from '../src/renderer/src/view/materias'
import type { MateriaDetalle, PasoDePractica, PracticaDeMateria } from '../src/shared/materias'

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
  it('el estado de la corrección manda, sin mayúsculas', () => {
    expect(practicaStatus(practica({ estado: 'VISTO', nota: '8', entrega: '2026-10-01T20:00:00' }), NOW)).toEqual({
      tone: 'info',
      icon: 'visibility',
      label: 'Visto'
    })
  })

  it('sin nota, el estado de la corrección, sin mayúsculas', () => {
    expect(practicaStatus(practica({ estado: 'A CORREGIR' }), NOW).label).toBe('A corregir')
  })

  it('entregada sin corregir', () => {
    expect(practicaStatus(practica({ entrega: '2026-09-29T15:13:00' }), NOW).label).toBe('Entregada')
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
  it('tipo, modalidad y nota', () => {
    expect(practicaLine(practica())).toBe('Obligatoria · Individual')
    expect(practicaLine(practica({ nombre: 'Actividad Práctica GRUPAL: CAJA BLANCA', nota: '8 (ocho)' }))).toBe('Obligatoria · Grupal · Nota 8 (ocho)')
    expect(practicaLine(practica({ historial: [entrega('2026-09-29T15:13:00', 'Grupo 05')] }))).toBe('Obligatoria · Grupal')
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
    expect(personName('FICCIÓN, ANA')).toBe('Ana Ficción')
    expect(personName('DE LA FICCIÓN, ANA BEATRIZ')).toBe('Ana Beatriz De La Ficción')
    expect(personName('Ana Ficción')).toBe('Ana Ficción')
  })

  it('cuándo llegó algo, con hoy y ayer', () => {
    expect(postedAt('2026-10-14T11:05:00', NOW)).toBe('Hoy 11:05')
    expect(postedAt('2026-10-13T23:58:00', NOW)).toBe('Ayer 23:58')
    expect(postedAt('2026-10-08T09:00:00', NOW)).toBe('Jue 08/10')
  })
})

describe('docente', () => {
  const materia = (over: Partial<MateriaDetalle>) => ({ mensajes: [], publicaciones: [], ...over }) as unknown as MateriaDetalle
  const mensaje = (remitente: string, rol: string | null) => ({ id: '1', fecha: '', remitente, rol, asunto: '', texto: null, enlace: '' })

  it('del último mensaje con rol, si no del foro', () => {
    expect(docente(materia({ mensajes: [mensaje('ALUMNO, BRUNO', null), mensaje('FICCIÓN, ANA', 'Tutor/a')] }))).toBe('Ana Ficción · Tutor/a')
    expect(docente(materia({ publicaciones: [{ id: '1', tema: '', autor: 'FICCIÓN, ANA', fecha: '', texto: '', enlace: '' }] }))).toBe('Ana Ficción')
    expect(docente(materia({}))).toBeNull()
  })
})

describe('calendar', () => {
  it('junta eventos y recordatorios por fecha', () => {
    const items = calendar(
      [{ fecha: '2026-11-04', nombre: 'Primer parcial', lugar: 'Aula 214', horario: '19:00 a 21:00' }],
      [{ id: 1, titulo: 'CAJA BLANCA', vence: '2026-10-16T23:59', estado: 'confirmado', practicaId: null, formato: null }]
    )
    expect(items.map((i) => i.titulo)).toEqual(['CAJA BLANCA', 'Primer parcial'])
    expect(items[1]).toEqual({ tipo: 'evento', fecha: '2026-11-04', titulo: 'Primer parcial', detalle: 'Aula 214. 19:00 a 21:00' })
  })
})

describe('entregar desde la práctica', () => {
  it('trae el formato anotado en un recordatorio enlazado', () => {
    const rec = (id: number, practicaId: string | null, formato: string | null) => ({ id, titulo: 'TP', vence: '2026-10-16T23:59', estado: 'confirmado' as const, practicaId, formato })
    const materia = { recordatorios: [rec(1, '90001', null), rec(2, '90002', 'PDF'), rec(3, '90001', 'Un .zip')] } as MateriaDetalle
    expect(practicaFormato(materia, '90001')).toBe('Un .zip')
    expect(practicaFormato(materia, '90003')).toBeNull()
  })

  it('ya tiene entrega si lo dice la lista o el historial', () => {
    const p = { entrega: null, historial: [] as PasoDePractica[] } as unknown as PracticaDeMateria
    const entrega: PasoDePractica = { tipo: 'entrega', fecha: '2026-09-29T18:00:00', numero: 1, archivo: null, grupo: null, mensaje: null }
    expect(hasDelivery(p)).toBe(false)
    expect(hasDelivery({ ...p, entrega: '2026-09-29' })).toBe(true)
    expect(hasDelivery({ ...p, historial: [entrega] })).toBe(true)
  })

  it('lo vencido va gris en todas las cuentas regresivas', () => {
    expect(URGENCY_TONE.past).toBe('neutral')
  })
})
