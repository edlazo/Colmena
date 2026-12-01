import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { ReminderStore } from '../src/core/db/reminders'
import { PanelQuery } from '../src/core/panel/panel-query'
import { PanelService } from '../src/core/panel/panel-service'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

const NOW = new Date(2026, 9, 14, 15, 2)
let db: AppDatabase
let reminders: ReminderStore

const service = () => new PanelService(db, reminders, new PanelQuery(db, { now: () => NOW }))

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  reminders = new ReminderStore(db, () => NOW)
  await db.write((tx) =>
    tx.run(
      `INSERT INTO recordatorios (id, origen, estado, titulo, vence, propuesta_vence, creado_el, cambio_el)
       VALUES (1, 'miel', 'por_verificar', 'TP 3', '2026-10-24T20:00', NULL, '2026-10-14T09:12', '2026-10-14T09:12'),
              (2, 'miel', 'confirmado', 'CAJA BLANCA', '2026-10-16T23:59', '2026-10-21T23:59', '2026-10-06T10:00', '2026-10-14T12:40')`
    )
  )
})

it('confirmar lo saca de "por verificar", avisa del cambio y devuelve el panel nuevo', async () => {
  const panel = service()
  let changes = 0
  panel.onChange(() => changes++)

  const after = await panel.confirm(1)

  expect(after.porVerificar).toEqual([])
  expect(after.proximas.find((p) => p.id === 1)?.estado).toBe('confirmado')
  expect(changes).toBe(1)
})

it('descartar lo saca también de las próximas entregas', async () => {
  const after = await service().discard(1)

  expect(after.proximas.map((p) => p.id)).toEqual([2])
})

it('aceptar una prórroga cambia la fecha; ignorarla la deja como estaba', async () => {
  const accepted = await service().acceptChange(2)
  expect(accepted.prorrogas).toEqual([])
  expect(accepted.proximas.find((p) => p.id === 2)?.vence).toBe('2026-10-21T23:59')
})

it('ignorar una prórroga deja la fecha anterior', async () => {
  const rejected = await service().rejectChange(2)
  expect(rejected.prorrogas).toEqual([])
  expect(rejected.proximas.find((p) => p.id === 2)?.vence).toBe('2026-10-16T23:59')
})

it('el cierre anotado se usa la próxima vez que se abre la app', async () => {
  const closed = new Date(2026, 9, 13, 23, 58)
  await db.write((tx) =>
    tx.run(
      `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES ('1001', 'Matemática Discreta', '3621', '01', 'Alumno/a', 0, 1)`
    )
  )
  await db.write((tx) =>
    tx.run(
      `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el)
       VALUES ('7', '1001', '2026-10-14T09:00:00', 'Ficción, Ana', 'Aviso', 0, 0, 0, 0, ?)`,
      [new Date(2026, 9, 14, 9).toISOString()]
    )
  )

  expect(service().get().mientrasCerrada).toBeNull()
  await service().recordClose(closed)

  expect(service().get().mientrasCerrada).toMatchObject({ desde: closed.toISOString(), mensajes: 1 })
})

describe('mientras no estabas: cuenta desde la última vez que se escondió la ventana', () => {
  const at = (day: number, hour: number, minute = 0) => new Date(2026, 9, day, hour, minute)
  const message = (id: string, seenAt: Date) =>
    db.write((tx) =>
      tx.run(
        `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el)
         VALUES (?, '1001', '2026-10-14T09:00:00', 'Ficción, Ana', ?, 0, 0, 0, 0, ?)`,
        [id, `Aviso ${id}`, seenAt.toISOString()]
      )
    )

  beforeEach(async () => {
    await db.write((tx) =>
      tx.run(
        `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES ('1001', 'Matemática Discreta', '3621', '01', 'Alumno/a', 0, 1)`
      )
    )
  })

  it('esconder la ventana cambia el "desde" sin reiniciar la app', async () => {
    const panel = service()
    await panel.recordClose(at(13, 23, 58))
    await message('7', at(14, 9))
    await panel.recordClose(at(14, 9, 30))
    await message('8', at(14, 15))

    expect(panel.get().mientrasCerrada).toMatchObject({ desde: at(14, 9, 30).toISOString(), mensajes: 1 })
  })

  it('"Nuevo" es solo lo que llegó después de esconder la ventana', async () => {
    const panel = service()
    await message('7', at(14, 9))
    await panel.recordClose(at(14, 9, 30))
    await message('8', at(14, 15))

    expect(panel.get().novedades.map((n) => [n.titulo, n.nuevo])).toEqual([
      ['Aviso 8', true],
      ['Aviso 7', false]
    ])
  })

  it('esconder la ventana avisa que cambió el panel, para que la pantalla lo vuelva a pedir', async () => {
    const panel = service()
    let changes = 0
    panel.onChange(() => changes++)

    await panel.recordClose(at(14, 9, 30))

    expect(changes).toBe(1)
  })
})
