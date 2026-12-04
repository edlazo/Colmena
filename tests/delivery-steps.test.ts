import { describe, expect, it } from 'vitest'
import { brakeBlock, countdownAnnouncement, deliveryStep, FIRST_STEP, groupChoices, resultEvent, type DeliveryEvent, type DeliveryStep } from '../src/renderer/src/view/delivery'
import type { FormularioDeEntrega } from '../src/shared/entregas'

const FORM: FormularioDeEntrega = { codPractica: '90001', docentes: [{ id: '0', nombre: 'Todos' }], grupal: false, grupos: [] }
const GRUPAL: FormularioDeEntrega = {
  ...FORM,
  grupal: true,
  grupos: [
    { id: '7003', nombre: 'Grupo 03' },
    { id: '0', nombre: 'Otro grupo' }
  ]
}

const run = (...events: DeliveryEvent[]): DeliveryStep => events.reduce(deliveryStep, FIRST_STEP)
const ENVIO = { token: '0c9b6f3e-2d7a-4b1c-9e8f-5a4d3c2b1a00', simulada: false }
const toCountdown = (form = FORM): DeliveryEvent[] => [{ type: 'continuar' }, { type: 'leido', form }, { type: 'confirmar', at: 1000, envio: ENVIO }]

describe('anuncio de la cuenta para deshacer', () => {
  it('se lee al empezar y en los últimos 3 segundos, no cada segundo', () => {
    expect([10, 9, 8, 7, 6, 5, 4, 3, 2, 1].map(countdownAnnouncement)).toEqual(['Quedan 10 segundos', '', '', '', '', '', '', 'Quedan 3 segundos', 'Quedan 2 segundos', 'Queda 1 segundo'])
  })
})

describe('pasos de la entrega', () => {
  it('archivo → leyendo → confirmar → cuenta → 0', () => {
    expect(run({ type: 'continuar' })).toEqual({ name: 'leyendo' })
    expect(run({ type: 'continuar' }, { type: 'leido', form: FORM })).toEqual({ name: 'confirmar', form: FORM })
    expect(run(...toCountdown())).toEqual({ name: 'cuenta', form: FORM, startedAt: 1000, envio: ENVIO })
    expect(run(...toCountdown(), { type: 'tick', at: 10_999 })).toMatchObject({ name: 'cuenta' })
    expect(run(...toCountdown(), { type: 'tick', at: 11_000 })).toEqual({ name: 'enviando', form: FORM, envio: ENVIO })
  })

  it('sin formulario, o si falla la lectura, vuelve al archivo con el motivo', () => {
    expect(run({ type: 'continuar' }, { type: 'leido', form: null })).toMatchObject({ name: 'archivo', error: expect.stringMatching(/no muestra el formulario/) })
    expect(run({ type: 'continuar' }, { type: 'fallo', error: 'Sin conexión' })).toEqual({ name: 'archivo', error: 'Sin conexión' })
  })

  it('una grupal sin un grupo propio para elegir no sigue: "Otro grupo" no alcanza', () => {
    const soloOtro = { ...GRUPAL, grupos: [{ id: '0', nombre: 'Otro grupo' }] }
    expect(run({ type: 'continuar' }, { type: 'leido', form: soloOtro })).toMatchObject({ name: 'archivo', error: expect.stringMatching(/desde MIeL/) })
    expect(run({ type: 'continuar' }, { type: 'leido', form: { ...GRUPAL, grupos: [] } })).toMatchObject({ name: 'archivo' })
    expect(run({ type: 'continuar' }, { type: 'leido', form: GRUPAL })).toMatchObject({ name: 'confirmar' })
  })

  it('cambiar el archivo borra el aviso de la lectura anterior', () => {
    expect(run({ type: 'continuar' }, { type: 'fallo', error: 'x' }, { type: 'cambiarArchivo' })).toEqual(FIRST_STEP)
  })

  it('deshacer solo vale durante la cuenta, y desde la cancelada se vuelve a confirmar', () => {
    const cancelada = run(...toCountdown(), { type: 'deshacer', motivo: 'Saltó el freno.' })
    expect(cancelada).toEqual({ name: 'cancelada', form: FORM, motivo: 'Saltó el freno.' })
    expect(deliveryStep(cancelada, { type: 'volver' })).toEqual({ name: 'confirmar', form: FORM })
    // Un aviso tardío (el freno, la ventana escondida) después de 0 no cambia nada: ya no se puede deshacer.
    expect(run(...toCountdown(), { type: 'tick', at: 20_000 }, { type: 'deshacer', motivo: null })).toEqual({ name: 'enviando', form: FORM, envio: ENVIO })
    expect(run({ type: 'deshacer', motivo: null })).toEqual(FIRST_STEP)
  })

  it('un evento fuera de lugar no hace nada: ni un segundo Confirmar ni Continuar mientras lee', () => {
    const cuenta = run(...toCountdown())
    expect(deliveryStep(cuenta, { type: 'confirmar', at: 5000, envio: ENVIO })).toBe(cuenta)
    expect(run({ type: 'continuar' }, { type: 'continuar' })).toEqual({ name: 'leyendo' })
    expect(run({ type: 'confirmar', at: 0, envio: ENVIO })).toEqual(FIRST_STEP)
  })
})

describe('después de la cuenta', () => {
  const COMPROBANTE = { fecha: '2026-10-16T16:40', archivo: 'caja.pdf', bytes: 2_516_582, simulada: true }
  const enviando = () => run(...toCountdown(), { type: 'tick', at: 11_000 })

  it('lo que responde el proceso principal se vuelve el paso siguiente', () => {
    expect(resultEvent({ estado: 'simulada', comprobante: COMPROBANTE })).toEqual({ type: 'enviada', comprobante: COMPROBANTE, enMiel: null })
    const enMiel = { fecha: '2026-10-16T16:40:12', numero: 2 }
    expect(resultEvent({ estado: 'registrada', comprobante: COMPROBANTE, enMiel })).toEqual({ type: 'enviada', comprobante: COMPROBANTE, enMiel })
    expect(resultEvent({ estado: 'sinConfirmar', comprobante: COMPROBANTE, detalle: 'MIeL no respondió en 60 segundos' })).toEqual({
      type: 'sinConfirmar',
      comprobante: COMPROBANTE,
      detalle: 'MIeL no respondió en 60 segundos'
    })
  })

  it('el comprobante llega solo mientras se envía', () => {
    expect(deliveryStep(enviando(), { type: 'enviada', comprobante: COMPROBANTE, enMiel: null })).toEqual({ name: 'enviada', form: FORM, comprobante: COMPROBANTE, enMiel: null })
    const enMiel = { fecha: '2026-10-16T16:40:12', numero: 2 }
    expect(deliveryStep(enviando(), { type: 'enviada', comprobante: COMPROBANTE, enMiel })).toMatchObject({ name: 'enviada', enMiel })
    expect(run(...toCountdown(), { type: 'enviada', comprobante: COMPROBANTE, enMiel: null })).toMatchObject({ name: 'cuenta' })
  })

  it('si salió y no se sabe si llegó, no ofrece volver a mandarla', () => {
    const incierta = deliveryStep(enviando(), { type: 'sinConfirmar', comprobante: COMPROBANTE, detalle: 'MIeL no respondió en 60 segundos' })
    expect(incierta).toEqual({ name: 'sinConfirmar', form: FORM, comprobante: COMPROBANTE, detalle: 'MIeL no respondió en 60 segundos' })
    expect(deliveryStep(incierta, { type: 'volver' })).toBe(incierta)
    expect(deliveryStep(incierta, { type: 'enviada', comprobante: COMPROBANTE, enMiel: null })).toBe(incierta)
  })

  it('si no la dejó salir, se vuelve a la confirmación', () => {
    const fallida = deliveryStep(enviando(), { type: 'noEnviada', error: 'El archivo está vacío.' })
    expect(fallida).toEqual({ name: 'noEnviada', form: FORM, error: 'El archivo está vacío.' })
    expect(deliveryStep(fallida, { type: 'volver' })).toEqual({ name: 'confirmar', form: FORM })
  })
})

describe('antes de pedir el formulario', () => {
  it('con el freno activado pide "Reanudar"; si vuelve solo, dice que hay que esperar', () => {
    expect(brakeBlock(null)).toBeNull()
    expect(brakeBlock({ status: 'running' })).toBeNull()
    expect(brakeBlock({ status: 'stopped', motivo: 'Lo detuviste con "Detener todo".', since: '', until: null })).toMatch(/Para entregar, tocá "Reanudar"/)
    expect(brakeBlock({ status: 'stopped', motivo: 'Lo detuviste.', since: '', until: null }, 'mandar el mensaje')).toMatch(/Para mandar el mensaje, tocá "Reanudar"/)
    expect(brakeBlock({ status: 'stopped', motivo: 'Se llegó a 300 peticiones en el día.', since: '', until: '2026-10-17T03:00:00.000Z' })).toMatch(/Cuando vuelva/)
    expect(brakeBlock({ status: 'cooling', motivo: 'Hubo 3 errores seguidos.', until: '' })).toMatch(/Cuando vuelva/)
  })

  it('"Otro grupo" no se ofrece', () => {
    expect(groupChoices(GRUPAL)).toEqual([{ id: '7003', nombre: 'Grupo 03' }])
  })
})
