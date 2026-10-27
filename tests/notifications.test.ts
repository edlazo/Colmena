import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'
import { MAX_SEPARATE, materialBody, Notifier, type Shown } from '../src/core/notifications/notifier'
import { NotificationPlanner } from '../src/core/notifications/planner'
import { NotificationStore } from '../src/core/notifications/store'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

let db: AppDatabase
let now: Date
let shownList: Shown[]
let notifier: Notifier
let store: NotificationStore

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))
const at = (day: number, h: number, m = 0) => new Date(2026, 9, day, h, m)

const reminder = (id: number, titulo: string, vence: string, estado = 'confirmado', creado = '2026-10-14T09:00', extra: { practica?: string; propuesta?: string } = {}) =>
  sql(
    `INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, propuesta_vence, creado_el, cambio_el)
     VALUES (?, 'miel', ?, ?, ?, '1001', ?, ?, ?, ?)`,
    [id, estado, titulo, vence, extra.practica ?? null, extra.propuesta ?? null, creado, creado]
  )

const message = (id: string, vistoEl: Date, rol: string | null = 'Tutor/a', comision = '1001') =>
  sql(
    `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol)
     VALUES (?, ?, '2026-10-14T09:00:00', 'Ferreyra, Diego', ?, 0, 0, 0, 0, ?, ?)`,
    [id, comision, `Asunto ${id}`, vistoEl.toISOString(), rol]
  )

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  now = at(14, 8)
  shownList = []
  store = new NotificationStore(db, () => now)
  notifier = new Notifier({ db, store, planner: new NotificationPlanner(db, () => now), show: (n) => shownList.push(n), now: () => now })
  await sql(
    `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida)
     VALUES ('1001', 'Matemática Discreta', '3621', '01', 'Alumno/a', 0, 1), ('1002', 'Análisis Matemático I', '3622', '01', 'Alumno/a', 1, 1)`
  )
  // La primera vez anota desde cuándo avisar: lo anterior no se avisa.
  await notifier.afterRound()
  now = at(14, 9)
})

describe('después de una vuelta', () => {
  it('avisa un mensaje de un docente una sola vez', async () => {
    await message('70002', at(14, 9))

    await notifier.afterRound()
    await notifier.afterRound()

    expect(shownList).toEqual([
      { tipo: 'docente', titulo: 'Ferreyra, Diego, Tutor/a', cuerpo: 'Asunto 70002. Matemática Discreta.', enlace: expect.stringContaining('/id/70002'), resumen: false }
    ])
    expect(store.list()).toHaveLength(1)
  })

  it('no avisa lo que la app vio antes de empezar a avisar', async () => {
    await message('70001', at(14, 7))

    await notifier.afterRound()

    expect(shownList).toEqual([])
  })

  it('no avisa mensajes de alumnos', async () => {
    await message('70003', at(14, 9), 'Alumno/a')

    await notifier.afterRound()

    expect(shownList).toEqual([])
  })

  it(`con más de ${MAX_SEPARATE} novedades sale un solo aviso, aunque el historial las guarde todas`, async () => {
    for (const id of ['1', '2', '3']) await message(id, at(14, 9))
    await message('4', at(14, 9), 'Tutor/a', '1002')

    await notifier.afterRound()

    expect(shownList).toEqual([{ tipo: 'docente', titulo: '4 novedades en 2 materias', cuerpo: 'Abrí Colmena para verlas.', enlace: null, resumen: true }])
    expect(store.list()).toHaveLength(4)
    expect(store.unreadCount()).toBe(4)
  })

  it('avisa una fecha detectada para verificar y una posible prórroga', async () => {
    await reminder(1, 'TP2', '2026-10-15T23:30', 'por_verificar', '2026-10-14T09:00')
    await reminder(2, 'CAJA BLANCA', '2026-10-16T23:59', 'confirmado', '2026-10-14T09:00', { propuesta: '2026-10-21T23:59' })

    await notifier.afterRound()

    expect(shownList.map((n) => [n.tipo, n.titulo])).toEqual([
      ['recordatorio', 'TP2 cierra el 15/10 23:30'],
      ['prorroga', 'CAJA BLANCA: 16/10 → 21/10']
    ])
  })
})

describe('entregas que se acercan', () => {
  it('avisa a los 3 días, a 1 día y a las 3 horas, una vez cada uno', async () => {
    await reminder(1, 'TPO N°2', '2026-10-17T23:30')

    now = at(14, 23, 31)
    await notifier.tick()
    await notifier.tick()
    now = at(16, 23, 31)
    await notifier.tick()
    now = at(17, 20, 31)
    await notifier.tick()

    expect(shownList.map((n) => n.titulo)).toEqual(['Faltan 3 días: TPO N°2', 'Mañana cierra TPO N°2', 'Quedan 2 horas: TPO N°2'])
  })

  it('si la app estuvo cerrada, solo avisa el más urgente', async () => {
    await reminder(1, 'TPO N°2', '2026-10-14T11:30')

    await notifier.tick()

    expect(shownList.map((n) => n.titulo)).toEqual(['Quedan 2 horas: TPO N°2'])
  })

  it('no avisa lo que no está confirmado ni lo que ya pasó', async () => {
    await reminder(1, 'Por verificar', '2026-10-14T11:30', 'por_verificar')
    await reminder(2, 'Entregado', '2026-10-14T11:30', 'entregado')
    await reminder(3, 'Pasado', '2026-10-14T08:30')

    await notifier.tick()

    expect(shownList).toEqual([])
  })

  it('si la entrega cambia de fecha, avisa de nuevo para la fecha nueva', async () => {
    await reminder(1, 'CAJA BLANCA', '2026-10-14T11:00')
    await notifier.tick()
    await sql(`UPDATE recordatorios SET vence = '2026-10-15T08:00' WHERE id = 1`)

    now = at(15, 6)
    await notifier.tick()

    expect(shownList.map((n) => n.titulo)).toEqual(['Quedan 2 horas: CAJA BLANCA', 'Quedan 2 horas: CAJA BLANCA'])
  })
})

it('el freno de emergencia se avisa y queda en el historial', async () => {
  let changes = 0
  notifier.onChange(() => changes++)

  await notifier.brakeTripped('MIeL respondió 503 (servicio no disponible).', at(14, 9).toISOString())
  await notifier.brakeTripped('MIeL respondió 503 (servicio no disponible).', at(14, 9).toISOString())

  expect(shownList).toEqual([
    { tipo: 'freno', titulo: 'Sincronización detenida', cuerpo: 'MIeL respondió 503 (servicio no disponible).', enlace: null, resumen: false }
  ])
  expect(changes).toBe(1)
})

it('avisa una sola vez que una entrega quedó registrada en MIeL', async () => {
  await sql(
    `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, previo, visto_el, cambio_el)
     VALUES ('1001', '90001', 'Guía de ejercicios N2', '', 'Obligatoria', 0, '2026-10-14T08:00:00Z', '2026-10-14T08:00:00Z')`
  )
  const entrega = { comisionId: '1001', practicaId: '90001', fecha: '2026-10-14T09:05:12', numero: 2 }

  await notifier.registered(entrega)
  await notifier.registered(entrega)
  await notifier.registered({ ...entrega, practicaId: '99999', numero: null })

  expect(shownList).toEqual([
    {
      tipo: 'registrada',
      titulo: 'Entrega registrada',
      cuerpo: 'Guía de ejercicios N2, como 2.ª entrega. Matemática Discreta.',
      enlace: '/portafolio/entregas/comision/1001/id/90001',
      resumen: false
    },
    { tipo: 'registrada', titulo: 'Entrega registrada', cuerpo: 'Matemática Discreta.', enlace: '/portafolio/entregas/comision/1001/id/99999', resumen: false }
  ])
})

it('marcar todo como leído deja el contador en cero', async () => {
  await message('70002', at(14, 9))
  await notifier.afterRound()
  expect(store.unreadCount()).toBe(1)

  await store.markAllRead()

  expect(store.unreadCount()).toBe(0)
  expect(store.list()[0]?.leida).toBe(true)
})

describe('material cargado', () => {
  /** Un archivo del material; `bajado` deja en la PC la misma versión que muestra MIeL. */
  const file = (comision: string, id: string, bajado: boolean, tipo = 'archivo') =>
    sql(
      `INSERT INTO material (comision_id, id, carpeta, seccion, orden, tipo, nombre, lectura, subida, bytes, url, visto_el, bajado_de)
       VALUES (?, ?, 'Unidad 1', 'Clase 1', 0, ?, 'Apunte', 'Obligatoria', '2026-08-10', 1024, '/x', '2026-10-14T08:00:00Z', ?)`,
      [comision, id, tipo, bajado ? '2026-08-10|1024' : null]
    )

  beforeEach(async () => {
    await sql("UPDATE comisiones SET material_bajado_el = '2026-10-14T09:00:00.000Z'")
  })

  it('avisa una sola vez por materia, con cuántos archivos tiene, sin contar links ni videos', async () => {
    await file('1001', '1', true)
    await file('1001', '2', true)
    await file('1001', '3', false, 'link')

    await notifier.materialLoaded(['1001'])
    await notifier.materialLoaded(['1001'])

    expect(shownList).toEqual([
      { tipo: 'material', titulo: 'Material cargado', cuerpo: 'Matemática Discreta: 2 archivos.', enlace: null, resumen: false }
    ])
    expect(store.list()[0]).toMatchObject({ tipo: 'material', titulo: 'Material cargado' })
  })

  it('dice cuántos no se pudieron bajar, y una materia sin archivos no avisa', async () => {
    await file('1001', '1', true)
    await file('1001', '2', false)

    await notifier.materialLoaded(['1001', '1002'])

    expect(shownList.map((n) => n.cuerpo)).toEqual(['Matemática Discreta: 1 de 2 archivos. Uno no se pudo bajar: se reintenta solo.'])
  })

  it('arma el texto en singular y en plural', () => {
    expect(materialBody('Física', 1, 1)).toBe('Física: 1 archivo.')
    expect(materialBody('Física', 3, 5)).toBe('Física: 3 de 5 archivos. 2 no se pudieron bajar: se reintenta solo.')
  })
})
