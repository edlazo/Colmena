import { describe, expect, it } from 'vitest'
import { MAX_ASUNTO, MAX_TEXTO } from '../src/shared/mensajes'
import {
  FIRST_MESSAGE_STEP,
  messageStep,
  recipientKey,
  recipientName,
  sentBoxPath,
  sentMessagePath,
  subjectProblem,
  textProblem,
  withPeriod,
  type MessageEvent,
  type MessageStep
} from '../src/renderer/src/view/mensajes'

const run = (...events: MessageEvent[]): MessageStep => events.reduce(messageStep, FIRST_MESSAGE_STEP)
const TOKEN = '0c9b6f3e-2d7a-4b1c-9e8f-5a4d3c2b1a00'
const EN_MIEL = { id: '70701', fecha: '2026-12-04T10:15:00' }
const toSending: MessageEvent[] = [{ type: 'enviar' }, { type: 'aceptar', token: TOKEN }]

describe('pasos del mensaje', () => {
  it('escribir → confirmar → enviando → enviado', () => {
    expect(run({ type: 'enviar' })).toEqual({ name: 'confirmar', error: null })
    expect(run(...toSending)).toEqual({ name: 'enviando', token: TOKEN, mandarIgual: false })
    expect(run(...toSending, { type: 'resultado', resultado: { estado: 'enviado', enMiel: EN_MIEL } })).toEqual({ name: 'enviado', enMiel: EN_MIEL })
  })

  it('desde la confirmación se vuelve a editar', () => {
    expect(run({ type: 'enviar' }, { type: 'editar' })).toEqual(FIRST_MESSAGE_STEP)
  })

  it('si no se sabe si llegó, queda sin confirmar con el detalle', () => {
    const detalle = 'MIeL recibió el mensaje, pero todavía no figura en la bandeja de enviados'
    expect(run(...toSending, { type: 'resultado', resultado: { estado: 'sinConfirmar', detalle } })).toEqual({ name: 'sinConfirmar', detalle })
  })

  it('si uno igual quedó sin confirmar y no aparece, no sale: se manda igual solo si se pide, con otro número', () => {
    const detalle = 'Un mensaje igual quedó sin confirmar y no aparece en la bandeja de enviados de MIeL'
    const anterior = run(...toSending, { type: 'resultado', resultado: { estado: 'anteriorSinEncontrar', detalle } })
    expect(anterior).toEqual({ name: 'anteriorSinEncontrar', detalle })

    const otro = '7a6b5c4d-3e2f-4a1b-8c9d-0e1f2a3b4c5d'
    expect(messageStep(anterior, { type: 'mandarIgual', token: otro })).toEqual({ name: 'enviando', token: otro, mandarIgual: true })
    // Desde otro paso no hace nada.
    expect(messageStep(run(...toSending), { type: 'mandarIgual', token: otro })).toEqual(run(...toSending))
    expect(run({ type: 'enviar' }, { type: 'mandarIgual', token: otro })).toEqual({ name: 'confirmar', error: null })
  })

  it('si no salió, vuelve a la confirmación con el motivo', () => {
    expect(run(...toSending, { type: 'noEnviado', error: 'Sin conexión' })).toEqual({ name: 'confirmar', error: 'Sin conexión' })
    // Al volver a aceptar, el error se va y sale con otro número.
    const otro = 'f1e2d3c4-b5a6-4978-8a6b-5c4d3e2f1a0b'
    expect(run(...toSending, { type: 'noEnviado', error: 'Sin conexión' }, { type: 'aceptar', token: otro })).toEqual({ name: 'enviando', token: otro, mandarIgual: false })
  })

  it('un evento fuera de su paso no cambia nada: un segundo "Enviar" no sale de nuevo', () => {
    const sending = run(...toSending)
    expect(messageStep(sending, { type: 'aceptar', token: 'otro' })).toBe(sending)
    expect(messageStep(sending, { type: 'editar' })).toBe(sending)
    expect(messageStep(FIRST_MESSAGE_STEP, { type: 'aceptar', token: TOKEN })).toBe(FIRST_MESSAGE_STEP)
    const sent = run(...toSending, { type: 'resultado', resultado: { estado: 'enviado', enMiel: EN_MIEL } })
    expect(messageStep(sent, { type: 'noEnviado', error: 'tarde' })).toBe(sent)
  })
})

describe('lo que se escribe', () => {
  it('el texto tiene que tener algo y no pasar el máximo, contado como en Rust', () => {
    expect(textProblem('Hola.')).toBeNull()
    expect(textProblem(' \n ')).toBe('Escribí el mensaje.')
    expect(textProblem('x'.repeat(MAX_TEXTO))).toBeNull()
    expect(textProblem('x'.repeat(MAX_TEXTO + 1))).toMatch(/pasa los 5000/)
    // Un emoji son dos, como en `encode_utf16`.
    expect(textProblem('😀'.repeat(MAX_TEXTO / 2 + 1))).not.toBeNull()
  })

  it('el asunto, en un renglón y sin pasar el máximo', () => {
    expect(subjectProblem('Consulta')).toBeNull()
    expect(subjectProblem('   ')).toBe('Falta el asunto.')
    expect(subjectProblem('ñ'.repeat(MAX_ASUNTO))).toBeNull()
    expect(subjectProblem('x'.repeat(MAX_ASUNTO + 1))).toMatch(/pasa los 200/)
    expect(subjectProblem('con\ttab')).toMatch(/un renglón/)
    expect(subjectProblem('con\u0085')).toMatch(/un renglón/)
  })
})

describe('destinatarios y enlaces', () => {
  it('un docente con su nombre, y "tutores" como todos los docentes', () => {
    expect(recipientName({ tipo: 'tutor', id: '501', nombre: 'Docente, Ana' })).toBe('Ana Docente')
    expect(recipientName({ tipo: 'tutores', id: '0', nombre: 'Todos los tutores' })).toBe('Todos los docentes de la materia')
    expect(recipientName({ tipo: 'tutores', id: '0', nombre: 'Todos los tutores' }, true)).toBe('todos los docentes de la materia')
    expect(recipientName({ tipo: 'tutor', id: '501', nombre: 'Docente, Ana' }, true)).toBe('Ana Docente')
    expect(recipientKey({ tipo: 'tutor', id: '501' })).not.toBe(recipientKey({ tipo: 'tutores', id: '501' }))
  })

  it('la bandeja de enviados y un enviado de MIeL', () => {
    expect(sentBoxPath('1001')).toBe('/mensajeria/salida/comision/1001')
    expect(sentMessagePath('1001', '70701')).toBe('/mensajeria/verSalida/comision/1001/pag/1/from/salida/id/70701')
  })

  it('los errores terminan en punto una sola vez', () => {
    expect(withPeriod('MIeL no deja responder ese mensaje')).toBe('MIeL no deja responder ese mensaje.')
    expect(withPeriod('Ya terminó. ')).toBe('Ya terminó.')
  })
})
