import { describe, expect, it } from 'vitest'
import { brakeBlock, deliveryStep, FIRST_STEP, groupChoices, type DeliveryEvent, type DeliveryStep } from '../src/renderer/src/view/delivery'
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
const toCountdown = (form = FORM): DeliveryEvent[] => [{ type: 'continuar' }, { type: 'leido', form }, { type: 'confirmar', at: 1000 }]

describe('pasos de la entrega', () => {
  it('archivo → leyendo → confirmar → cuenta → 0', () => {
    expect(run({ type: 'continuar' })).toEqual({ name: 'leyendo' })
    expect(run({ type: 'continuar' }, { type: 'leido', form: FORM })).toEqual({ name: 'confirmar', form: FORM })
    expect(run(...toCountdown())).toEqual({ name: 'cuenta', form: FORM, startedAt: 1000 })
    expect(run(...toCountdown(), { type: 'tick', at: 10_999 })).toMatchObject({ name: 'cuenta' })
    expect(run(...toCountdown(), { type: 'tick', at: 11_000 })).toEqual({ name: 'enviando', form: FORM })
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
    expect(run(...toCountdown(), { type: 'tick', at: 20_000 }, { type: 'deshacer', motivo: null })).toEqual({ name: 'enviando', form: FORM })
    expect(run({ type: 'deshacer', motivo: null })).toEqual(FIRST_STEP)
  })

  it('un evento fuera de lugar no hace nada: ni un segundo Confirmar ni Continuar mientras lee', () => {
    const cuenta = run(...toCountdown())
    expect(deliveryStep(cuenta, { type: 'confirmar', at: 5000 })).toBe(cuenta)
    expect(run({ type: 'continuar' }, { type: 'continuar' })).toEqual({ name: 'leyendo' })
    expect(run({ type: 'confirmar', at: 0 })).toEqual(FIRST_STEP)
  })
})

describe('después de la cuenta', () => {
  const COMPROBANTE = { fecha: '2026-10-16T16:40', archivo: 'caja.pdf', bytes: 2_516_582, simulada: true }
  const enviando = () => run(...toCountdown(), { type: 'tick', at: 11_000 })

  it('el comprobante llega solo mientras se envía', () => {
    expect(deliveryStep(enviando(), { type: 'enviada', comprobante: COMPROBANTE })).toEqual({ name: 'enviada', form: FORM, comprobante: COMPROBANTE })
    expect(run(...toCountdown(), { type: 'enviada', comprobante: COMPROBANTE })).toMatchObject({ name: 'cuenta' })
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
    expect(brakeBlock({ status: 'stopped', motivo: 'Lo detuviste con "Detener todo".', since: '', until: null })).toMatch(/tocá "Reanudar"/)
    expect(brakeBlock({ status: 'stopped', motivo: 'Se llegó a 300 peticiones en el día.', since: '', until: '2026-10-17T03:00:00.000Z' })).toMatch(/Cuando vuelva/)
    expect(brakeBlock({ status: 'cooling', motivo: 'Hubo 3 errores seguidos.', until: '' })).toMatch(/Cuando vuelva/)
  })

  it('"Otro grupo" no se ofrece', () => {
    expect(groupChoices(GRUPAL)).toEqual([{ id: '7003', nombre: 'Grupo 03' }])
  })
})
