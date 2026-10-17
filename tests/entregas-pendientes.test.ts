import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'
import { DIAS_DE_BUSQUEDA, EntregasPendientes, type EntregaSinConfirmar } from '../src/core/entregas/pendientes'
import { Notifier, type Shown } from '../src/core/notifications/notifier'
import { NotificationPlanner } from '../src/core/notifications/planner'
import { NotificationStore } from '../src/core/notifications/store'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

let db: AppDatabase
let now: Date
let pendientes: EntregasPendientes

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))

/** Una entrega del historial guardado de la práctica 90001. */
const entrega = (numero: number, fecha: string, archivo: string | null, vistoEl = now) =>
  sql(
    `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, visto_el)
     VALUES ('1001', '90001', 'entrega', ?, ?, ?, ?)`,
    [fecha, numero, archivo, vistoEl.toISOString()]
  )

const enviada = new Date('2026-10-17T13:05:00.000Z')
const PENDIENTE: EntregaSinConfirmar = { comisionId: '1001', practicaId: '90001', archivo: 'tp.pdf', entregasAntes: 1, enviadaEl: enviada.toISOString() }

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  now = new Date('2026-10-17T13:30:00.000Z')
  pendientes = new EntregasPendientes(db, () => now)
  await sql(
    `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, practicas_leidas_el)
     VALUES ('1001', 'Matemática Discreta', '3621', '01', 'Alumno/a', 0, 1, '2026-10-17T12:00:00.000Z'),
            ('1002', 'Análisis Matemático I', '3622', '01', 'Alumno/a', 1, 1, '2026-10-17T12:00:00.000Z')`
  )
  await sql(
    `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, previo, visto_el, cambio_el)
     VALUES ('1001', '90001', 'Guía 2', 'Unidad 1', 'Obligatoria', 0, '2026-10-01T10:00:00.000Z', '2026-10-01T10:00:00.000Z')`
  )
  await entrega(1, '2026-10-03T21:05:40', 'v1.pdf', new Date('2026-10-04T10:00:00.000Z'))
})

describe('entregas sin confirmar', () => {
  it('la vuelta siguiente lee la lista de prácticas de su comisión una sola vez', async () => {
    expect(pendientes.comisiones()).toEqual([])
    await pendientes.add(PENDIENTE)
    expect(pendientes.comisiones()).toEqual(['1001'])

    // Una vuelta leyó la lista después de que salió: de ahí en adelante, la sigue la revisión completa.
    await sql(`UPDATE comisiones SET practicas_leidas_el = '2026-10-17T13:10:00.000Z' WHERE id = '1001'`)
    expect(pendientes.comisiones()).toEqual([])
  })

  it('cuando aparece en el historial con el mismo archivo, la devuelve una sola vez', async () => {
    await pendientes.add(PENDIENTE)
    expect(await pendientes.check()).toEqual([])

    await entrega(2, '2026-10-17T10:05:12', 'tp.pdf')
    expect(await pendientes.check()).toEqual([{ comisionId: '1001', practicaId: '90001', fecha: '2026-10-17T10:05:12', numero: 2 }])
    expect(await pendientes.check()).toEqual([])
    expect(pendientes.comisiones()).toEqual([])
  })

  it('al confirmarla en el momento se borra y no se sigue buscando', async () => {
    await pendientes.add(PENDIENTE)
    await pendientes.remove(PENDIENTE)
    await entrega(2, '2026-10-17T10:05:12', 'tp.pdf')
    expect(pendientes.comisiones()).toEqual([])
    expect(await pendientes.check()).toEqual([])
  })

  it('la encuentra aunque MIeL muestre el nombre con otros espacios, signos o mayúsculas', async () => {
    await pendientes.add(PENDIENTE)
    await entrega(2, '2026-10-17T10:05:12', 'TP.PDF')
    expect(await pendientes.check()).toMatchObject([{ numero: 2 }])
  })

  it('la entrega de más de un compañero, con otro archivo, no es la suya: la sigue buscando', async () => {
    await pendientes.add(PENDIENTE)
    await entrega(2, '2026-10-17T10:04:00', 'de-un-companero.pdf')
    expect(await pendientes.check()).toEqual([])

    await entrega(3, '2026-10-17T10:05:12', 'tp.pdf')
    expect(await pendientes.check()).toEqual([{ comisionId: '1001', practicaId: '90001', fecha: '2026-10-17T10:05:12', numero: 3 }])
  })

  it('una entrega que ya estaba antes de enviar no cuenta, aunque sea del mismo archivo', async () => {
    await pendientes.add({ ...PENDIENTE, archivo: 'v1.pdf' })
    expect(await pendientes.check()).toEqual([])

    // Ni una guardada antes de enviar, aunque el historial tenga más entregas de las que mostraba MIeL.
    await pendientes.add({ ...PENDIENTE, archivo: 'v1.pdf', entregasAntes: 0, enviadaEl: '2026-10-17T13:06:00.000Z' })
    expect(await pendientes.check()).toEqual([])
  })

  it(`pasados ${DIAS_DE_BUSQUEDA} días sin aparecer, se deja de buscar`, async () => {
    await pendientes.add(PENDIENTE)
    now = new Date(enviada.getTime() + DIAS_DE_BUSQUEDA * 24 * 60 * 60_000 - 60_000)
    await pendientes.check()
    expect(pendientes.comisiones()).toEqual(['1001'])

    now = new Date(enviada.getTime() + DIAS_DE_BUSQUEDA * 24 * 60 * 60_000 + 60_000)
    expect(await pendientes.check()).toEqual([])
    expect(pendientes.comisiones()).toEqual([])
    // Si aparece después, ya no se avisa: la persona la revisó en MIeL.
    await entrega(2, '2026-10-20T10:05:12', 'tp.pdf')
    expect(await pendientes.check()).toEqual([])
  })

  it('al aparecer sale el aviso "Entrega registrada", con el número de entrega', async () => {
    const shown: Shown[] = []
    const notifier = new Notifier({
      db,
      store: new NotificationStore(db, () => now),
      planner: new NotificationPlanner(db, () => now),
      show: (n) => shown.push(n),
      now: () => now
    })
    await pendientes.add(PENDIENTE)
    await entrega(2, '2026-10-17T10:05:12', 'tp.pdf')

    for (const registrada of await pendientes.check()) await notifier.registered(registrada)

    expect(shown).toEqual([
      {
        tipo: 'registrada',
        titulo: 'Entrega registrada',
        cuerpo: 'Guía 2, como 2.ª entrega. Matemática Discreta.',
        enlace: '/portafolio/entregas/comision/1001/id/90001',
        resumen: false
      }
    ])
  })

  it('si la comisión ya no está en MIeL, se borra con ella', async () => {
    await pendientes.add(PENDIENTE)
    await sql(`DELETE FROM comisiones WHERE id = '1001'`)
    expect(pendientes.comisiones()).toEqual([])
    expect(await pendientes.check()).toEqual([])
  })
})
