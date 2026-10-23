import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'
import { ReminderStore } from '../src/core/db/reminders'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

let db: AppDatabase
let now: Date
let store: ReminderStore

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))

const message = (id: string, texto: string | null, rol = 'Tutor/a', fecha = '2026-10-01T10:00:00') =>
  sql(
    `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto)
     VALUES (?, '1001', ?, 'Docente, Ana', ?, 1, 0, 0, 0, ?, ?, ?)`,
    [id, fecha, `Asunto ${id}`, fecha, rol, texto]
  )

const forumPost = (id: string, texto: string) =>
  sql(
    `INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el)
     VALUES (?, '80001', ?, 'Docente, Ana', 'Tutor/a', '2026-10-02T09:00:00', ?, '2026-10-02T09:00:00')`,
    [id, id, texto]
  )

const practica = (id: string, vencimiento: string | null, entrega: string | null = null) =>
  sql(
    `INSERT OR REPLACE INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, previo, visto_el, cambio_el)
     VALUES ('1001', ?, ?, 'Unidad 1', 'Obligatoria', ?, ?, 0, '2026-10-01', '2026-10-01')`,
    [id, `TP ${id}`, vencimiento, entrega]
  )

const reminders = () =>
  db.all<{ id: number; origen: string; estado: string; titulo: string; vence: string; propuesta_vence: string | null }>(
    'SELECT id, origen, estado, titulo, vence, propuesta_vence FROM recordatorios ORDER BY id'
  )
const sources = (id: number) =>
  db.all('SELECT tipo, fuente_id, enlace FROM recordatorio_fuentes WHERE recordatorio_id = ? ORDER BY tipo, fuente_id', [id])

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  now = new Date(2026, 9, 5, 12, 0)
  store = new ReminderStore(db, () => now)
  await sql(`INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1)`)
  await sql(
    `INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el)
     VALUES ('80001', '1001', 'Consultas', '', 1, 1, 1, NULL, 0, 0, '2026-10-01', '2026-10-01')`
  )
})

describe('detectados en MIeL', () => {
  it('un plazo en un mensaje de un docente crea un recordatorio por verificar, con su fuente', async () => {
    await message('70002', 'La entrega del TP 1 es el viernes 17/10 hasta las 23:59.')

    expect(await store.refresh()).toBe(1)

    const [r] = reminders()
    expect(r).toMatchObject({ origen: 'miel', estado: 'por_verificar', titulo: 'Asunto 70002', vence: '2026-10-17T23:59' })
    expect(sources(r!.id)).toEqual([
      { tipo: 'mensaje', fuente_id: '70002', enlace: '/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002' }
    ])
  })

  it('ignora los mensajes de alumnos, los que no se abrieron y los plazos que ya pasaron', async () => {
    await message('70001', 'La entrega es el 17/10.', 'Alumno/a')
    await message('70002', null)
    await message('70003', 'La entrega era el 2/10.')

    expect(await store.refresh()).toBe(0)
    expect(reminders()).toEqual([])
  })

  it('el mismo plazo en un mensaje y en el foro queda como un solo recordatorio con las dos fuentes', async () => {
    await message('70002', 'La entrega del TP 1 es el 17/10.')
    await forumPost('91', 'Recuerden: la entrega del TP 1 es el 17/10 a las 23:59.')

    await store.refresh()

    expect(reminders()).toHaveLength(1)
    expect(sources(reminders()[0]!.id).map((s: Record<string, unknown>) => s['tipo'])).toEqual(['foro', 'mensaje'])
  })

  it('no lo repite en la vuelta siguiente, ni vuelve a crear uno descartado', async () => {
    await message('70002', 'La entrega del TP 1 es el 17/10.')
    await store.refresh()
    await store.discard(reminders()[0]!.id)

    expect(await store.refresh()).toBe(0)
    expect(reminders().map((r) => r.estado)).toEqual(['descartado'])
  })

  it('lo que el usuario editó no se pisa en la vuelta siguiente', async () => {
    await message('70002', 'La entrega del TP 1 es el 17/10.')
    await store.refresh()
    const id = reminders()[0]!.id
    await store.edit(id, { titulo: 'TP 1 de Álgebra', vence: '2026-10-17T20:00' })

    await message('70004', 'Otra vez: la entrega del TP 1 es el 17/10.')
    await store.refresh()

    expect(reminders()).toEqual([
      { id, origen: 'miel', estado: 'confirmado', titulo: 'TP 1 de Álgebra', vence: '2026-10-17T20:00', propuesta_vence: null }
    ])
    expect(sources(id)).toHaveLength(2)
  })

  it('un evento futuro del calendario crea un recordatorio con su horario', async () => {
    await sql(
      `INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
       VALUES ('1001', '2026-10-30', 'Álgebra', 'Primer parcial', 'Aula 12', '19:00', 1, '2026-10-01')`
    )

    await store.refresh()

    expect(reminders()).toMatchObject([{ titulo: 'Primer parcial', vence: '2026-10-30T19:00', estado: 'por_verificar' }])
  })

  it('un evento que no es una entrega ni un examen (una clase, un feriado) no crea recordatorio', async () => {
    await sql(
      `INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
       VALUES ('1001', '2026-10-20', 'Álgebra', 'Clase de consulta', 'Aula 3', '18:00', 1, '2026-10-01'),
              (NULL, '2026-10-12', 'Calendario personal', 'Feriado', '', '', 1, '2026-10-01')`
    )

    await store.refresh()

    expect(reminders()).toEqual([])
  })
})

describe('prórrogas', () => {
  beforeEach(async () => {
    await message('70002', 'La entrega del TP 1 es el 17/10.')
    await store.refresh()
  })

  it('una prórroga que nombra la fecha anterior propone la nueva en ese recordatorio', async () => {
    await forumPost('92', 'Hay prórroga: el TP 1 pasa del 17/10 al 24/10.')

    expect(await store.refresh()).toBe(0)

    expect(reminders()).toMatchObject([{ vence: '2026-10-17T23:59', propuesta_vence: '2026-10-24T23:59' }])
  })

  it('aceptarla cambia la fecha; rechazarla la deja como estaba', async () => {
    await forumPost('92', 'Hay prórroga: el TP 1 pasa del 17/10 al 24/10.')
    await store.refresh()
    const id = reminders()[0]!.id

    await store.acceptProposal(id)
    expect(reminders()[0]).toMatchObject({ vence: '2026-10-24T23:59', propuesta_vence: null })

    await forumPost('93', 'Nueva fecha: el TP 1 pasa del 24/10 al 31/10.')
    await store.refresh()
    await store.rejectProposal(id)
    expect(reminders()[0]).toMatchObject({ vence: '2026-10-24T23:59', propuesta_vence: null })
  })

  it('sin fecha anterior, propone solo si hay un único recordatorio cerca', async () => {
    await forumPost('92', 'Se extiende la entrega hasta el 24/10.')

    await store.refresh()

    expect(reminders()).toMatchObject([{ propuesta_vence: '2026-10-24T23:59' }])
  })

  it('con dudas sobre a cuál se refiere, crea uno nuevo por verificar en vez de adivinar', async () => {
    await message('70005', 'El parcial es el 20/10.')
    await store.refresh()
    await forumPost('92', 'Se extiende la entrega hasta el 24/10.')

    await store.refresh()

    expect(reminders().map((r) => [r.vence, r.propuesta_vence])).toEqual([
      ['2026-10-17T23:59', null],
      ['2026-10-20T23:59', null],
      ['2026-10-24T23:59', null]
    ])
  })
})

describe('prácticas', () => {
  it('el vencimiento de una práctica crea un recordatorio enlazado; si cambia en MIeL, lo propone', async () => {
    await practica('90001', '2026-10-20')
    await store.refresh()
    expect(reminders()).toMatchObject([{ titulo: 'TP 90001', vence: '2026-10-20T23:59' }])

    await practica('90001', '2026-10-27')
    await store.refresh()

    expect(reminders()).toMatchObject([{ vence: '2026-10-20T23:59', propuesta_vence: '2026-10-27T23:59' }])
  })

  it('queda entregado cuando MIeL muestra la entrega', async () => {
    await practica('90001', '2026-10-20')
    await store.refresh()

    await practica('90001', '2026-10-20', '2026-10-18T21:05:00')
    await store.refresh()

    expect(reminders().map((r) => r.estado)).toEqual(['entregado'])
  })
})

describe('correcciones', () => {
  const correccion = (fecha: string, observaciones: string) =>
    sql(
      `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, estado, observaciones, corrector, visto_el)
       VALUES ('1001', '90001', 'correccion', ?, 'A CORREGIR', ?, 'DOCENTE, ANA', ?)`,
      [fecha, observaciones, fecha]
    )

  it('un plazo en las observaciones crea un recordatorio enlazado a la práctica', async () => {
    await practica('90001', null, '2026-10-03T21:05:40')
    await correccion('2026-10-04T18:30:00', 'Falta el ejercicio 3. Vuelvan a entregar antes del 24/10.')

    expect(await store.refresh()).toBe(1)

    const [r] = reminders()
    expect(r).toMatchObject({ titulo: 'TP 90001', vence: '2026-10-24T23:59', estado: 'por_verificar' })
    expect(sources(r!.id)).toEqual([
      { tipo: 'correccion', fuente_id: '1001/90001/2026-10-04T18:30:00', enlace: '/portafolio/entregas/comision/1001/id/90001' }
    ])
  })

  it('la entrega anterior a la corrección no lo da por entregado; una nueva, sí', async () => {
    await practica('90001', null, '2026-10-03T21:05:40')
    await correccion('2026-10-04T18:30:00', 'Vuelvan a entregar antes del 24/10.')
    await store.refresh()
    expect(reminders().map((r) => r.estado)).toEqual(['por_verificar'])

    await practica('90001', null, '2026-10-10T20:00:00')
    await store.refresh()

    expect(reminders().map((r) => r.estado)).toEqual(['entregado'])
  })

  it('una reentrega el mismo día de la corrección, con la lista mostrando solo el día, cuenta', async () => {
    await practica('90001', null, '2026-10-03')
    await correccion('2026-10-04T10:00:00', 'Vuelvan a entregar antes del 24/10.')
    await store.refresh()

    await practica('90001', null, '2026-10-04')
    await store.refresh()

    expect(reminders().map((r) => r.estado)).toEqual(['entregado'])
  })

  it('con el detalle abierto manda la hora del historial: una entrega de antes de la corrección, del mismo día, no cuenta', async () => {
    await practica('90001', null, '2026-10-04')
    await sql(
      `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, visto_el)
       VALUES ('1001', '90001', 'entrega', '2026-10-04T08:00:00', 1, 'x')`
    )
    await correccion('2026-10-04T10:00:00', 'Vuelvan a entregar antes del 24/10.')

    await store.refresh()

    expect(reminders().map((r) => r.estado)).toEqual(['por_verificar'])
  })
})

describe('avisos de cambio', () => {
  it('cargar un recordatorio avisa, ya guardado, para que Google Calendar lo sume enseguida', async () => {
    const seen: string[][] = []
    store.onChange(() => seen.push(reminders().map((r) => r.titulo)))

    await store.createManual({ titulo: 'TP 2', vence: '2026-10-10T23:59' })

    expect(seen).toEqual([['TP 2']])
  })

  it('cada cambio de la persona también avisa; lo que cambia una vuelta no', async () => {
    let avisos = 0
    store.onChange(() => avisos++)
    await message('70002', 'La entrega del TP 1 es el 17/10.')
    await store.refresh()
    expect(avisos).toBe(0)
    const id = reminders()[0]!.id

    await store.confirm(id)
    await store.edit(id, { notas: 'En PDF' })
    await forumPost('92', 'Hay prórroga: el TP 1 pasa del 17/10 al 24/10.')
    await store.refresh()
    await store.acceptProposal(id)
    await forumPost('93', 'Nueva fecha: el TP 1 pasa del 24/10 al 31/10.')
    await store.refresh()
    await store.rejectProposal(id)
    await store.discard(id)
    await store.restore(id)
    await store.markDelivered(id)

    expect(avisos).toBe(7)
  })
})

describe('estados', () => {
  it('uno confirmado vence si pasa la fecha sin entrega; uno por verificar no', async () => {
    const manual = await store.createManual({ titulo: 'Leer el apunte', vence: '2026-10-06T10:00' })
    await message('70002', 'La entrega del TP 1 es el 6/10 a las 09:00.')
    await store.refresh()

    now = new Date(2026, 9, 6, 12, 0)
    await store.refresh()

    expect(reminders().map((r) => [r.id === manual ? 'manual' : 'miel', r.estado])).toEqual([
      ['manual', 'vencido'],
      ['miel', 'por_verificar']
    ])
  })

  it('uno creado a mano nace confirmado; "Lo entregó otro compañero" lo da por entregado', async () => {
    const id = await store.createManual({ titulo: 'TP grupal', vence: '2026-10-10T23:59', formato: 'PDF' })
    expect(reminders()).toMatchObject([{ origen: 'manual', estado: 'confirmado' }])

    await store.markDelivered(id)

    expect(reminders()).toMatchObject([{ estado: 'entregado' }])
  })

  it('uno vencido se puede descartar', async () => {
    const id = await store.createManual({ titulo: 'Leer el apunte', vence: '2026-10-06T10:00' })
    now = new Date(2026, 9, 6, 12, 0)
    await store.refresh()

    await store.discard(id)

    expect(reminders().map((r) => r.estado)).toEqual(['descartado'])
  })

  it('confirmar o editar uno por verificar lo pasa a confirmado', async () => {
    await message('70002', 'La entrega del TP 1 es el 17/10.')
    await message('70003', 'El parcial es el 20/10.')
    await store.refresh()
    const [first, second] = reminders()

    await store.confirm(first!.id)
    await store.edit(second!.id, { notas: 'Estudiar unidad 3' })

    expect(reminders().map((r) => r.estado)).toEqual(['confirmado', 'confirmado'])
  })

  it('al editar solo se tocan los campos editables', async () => {
    const id = await store.createManual({ titulo: 'TP', vence: '2026-10-10T23:59' })

    await store.edit(id, { titulo: 'TP 2', estado: 'entregado' } as never)

    expect(reminders()).toMatchObject([{ titulo: 'TP 2', estado: 'confirmado' }])
  })
})
