import { describe, expect, it } from 'vitest'
import { deliveryNumber, dropProblem, fileProblem, fileSize, MAX_BYTES, practiceNotes, secondsLeft } from '../src/renderer/src/view/delivery'
import type { PasoDePractica, PracticaDeMateria } from '../src/shared/materias'

const practica = (over: Partial<PracticaDeMateria> = {}): PracticaDeMateria => ({
  id: '90001',
  nombre: 'Guía de ejercicios N2',
  unidad: 'Unidad 2',
  tipo: 'Obligatoria',
  vencimiento: null,
  entrega: null,
  correccion: null,
  estado: null,
  nota: null,
  historial: [],
  enlace: '/x',
  ...over
})

const entrega = (fecha: string, grupo: string | null = null): PasoDePractica => ({ tipo: 'entrega', fecha, numero: null, archivo: null, grupo, mensaje: null })

describe('entregar', () => {
  it('solo se toma un archivo suelto: ni varios ni una carpeta', () => {
    expect(dropProblem(1, false)).toBeNull()
    expect(dropProblem(2, false)).toMatch(/varios archivos/)
    expect(dropProblem(1, true)).toMatch(/una carpeta/)
  })

  it('el archivo no puede estar vacío ni pasar los 40 MB', () => {
    expect(fileProblem(2.4 * 1024 * 1024)).toBeNull()
    expect(fileProblem(MAX_BYTES)).toBeNull()
    expect(fileProblem(0)).toMatch(/^El archivo está vacío/)
    expect(fileProblem(52.3 * 1024 * 1024)).toBe('Pesa 12,3 MB más de lo que acepta MIeL. Comprimilo o dividilo, y elegí otro archivo.')
  })

  it('el peso del archivo, en la unidad que se lee mejor', () => {
    expect(fileSize(0)).toBe('0 bytes')
    expect(fileSize(1)).toBe('1 byte')
    expect(fileSize(850 * 1024)).toBe('850 KB')
    expect(fileSize(2.4 * 1024 * 1024)).toBe('2,4 MB')
    expect(fileSize(52.3 * 1024 * 1024)).toBe('52,3 MB')
    expect(fileSize(45 * 1024 * 1024)).toBe('45 MB')
    expect(fileSize(1.3 * 1024 ** 3)).toBe('1,3 GB')
  })
})

describe('lo que avisa de la práctica', () => {
  it('nada si es individual y sin entregas', () => {
    expect(practiceNotes(practica())).toEqual({ grupal: null, previa: null })
  })

  it('una entrega anterior: la próxima es la siguiente y la anterior no se borra', () => {
    const notes = practiceNotes(practica({ historial: [entrega('2026-09-29T18:00:00')] }))
    expect(notes.previa).toBe('Ya entregaste el 29/09. Esto queda como 2.ª entrega y la anterior no se borra.')
  })

  it('grupal, con el grupo que entregó', () => {
    const notes = practiceNotes(practica({ historial: [entrega('2026-10-02T10:00:00', 'Grupo 05'), entrega('2026-09-29T18:00:00', 'Grupo 05')] }))
    expect(notes.grupal).toBe('Es grupal: se entrega por el Grupo 05. Vale para todo el grupo.')
    expect(notes.previa).toBe('Tu grupo ya entregó el 02/10. Esto queda como 3.ª entrega y la anterior no se borra.')
  })

  it('grupal por el nombre, todavía sin grupo conocido', () => {
    expect(practiceNotes(practica({ nombre: 'Actividad Práctica GRUPAL: CAJA BLANCA' })).grupal).toBe('Es grupal: la entrega vale para todo tu grupo.')
  })

  it('sin historial abierto, la fecha de entrega de la lista igual avisa', () => {
    expect(practiceNotes(practica({ entrega: '2026-09-29' })).previa).toBe('Ya entregaste el 29/09. Esto queda como otra entrega y la anterior no se borra.')
    expect(practiceNotes(practica({ entrega: '' })).previa).toBeNull()
  })
})

describe('confirmación', () => {
  it('el número de entrega y que la anterior queda guardada', () => {
    expect(deliveryNumber(practica())).toBe('1.ª entrega')
    expect(deliveryNumber(practica({ historial: [entrega('2026-09-29T18:00:00')] }))).toBe('2.ª entrega. La del 29/09 queda guardada en MIeL.')
    expect(deliveryNumber(practica({ entrega: 'Entregada' }))).toBe('Otra entrega. La anterior queda guardada en MIeL.')
  })

  it('la cuenta para deshacer va de 10 a 0 y no baja de 0', () => {
    expect(secondsLeft(0, 0)).toBe(10)
    expect(secondsLeft(0, 200)).toBe(10)
    expect(secondsLeft(0, 1000)).toBe(9)
    expect(secondsLeft(0, 9999)).toBe(1)
    expect(secondsLeft(0, 10_000)).toBe(0)
    expect(secondsLeft(0, 60_000)).toBe(0)
  })
})
