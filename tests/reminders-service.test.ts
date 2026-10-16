import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'
import { ReminderStore } from '../src/core/db/reminders'
import { PanelService } from '../src/core/panel/panel-service'
import { RemindersService } from '../src/core/reminders/reminders-service'
import { reminderData } from '../src/main/reminders-ipc'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

const NOW = new Date(2026, 9, 14, 15, 2)
let db: AppDatabase
let service: RemindersService
let changes: number

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))
const reminder = (id: number, estado: string, titulo: string, vence: string, practica: string | null = null) =>
  sql(
    `INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, creado_el, cambio_el)
     VALUES (?, 'miel', ?, ?, ?, '1001', ?, '2026-10-01T10:00', '2026-10-01T10:00')`,
    [id, estado, titulo, vence, practica]
  )
const estados = () => Object.fromEntries(service.list().map((r) => [r.titulo, r.estado]))

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  const store = new ReminderStore(db, () => NOW)
  const panel = new PanelService(db, store)
  changes = 0
  panel.onChange(() => changes++)
  service = new RemindersService(db, store, panel)
  await sql(`INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES ('1001', 'Calidad de Software', '3621', '01-1300', 'Alumno/a', 0, 1)`)
})

describe('list', () => {
  it('primero lo que pide atención y, dentro de cada estado, por fecha', async () => {
    await reminder(1, 'descartado', 'Lectura', '2026-10-05T23:59')
    await reminder(2, 'confirmado', 'TP 2', '2026-10-20T23:59')
    await reminder(3, 'por_verificar', 'TP 3', '2026-10-23T20:00')
    await reminder(4, 'confirmado', 'TP 1', '2026-10-16T20:00')
    await reminder(5, 'vencido', 'Cuestionario', '2026-10-01T18:00')
    await reminder(6, 'entregado', 'TP 0', '2026-09-30T23:59')

    expect(service.list().map((r) => r.titulo)).toEqual(['TP 3', 'TP 1', 'TP 2', 'Cuestionario', 'TP 0', 'Lectura'])
  })

  it('trae la materia, la práctica enlazada, si es grupal y la fuente', async () => {
    await sql(
      `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, entrega, previo, visto_el, cambio_el)
       VALUES ('1001', '90001', 'Actividad Práctica: CAJA BLANCA', 'Unidad 3', 'Obligatoria', '2026-10-12T18:05:00', 0, '2026-10-01', '2026-10-01')`
    )
    await sql(
      `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, grupo, visto_el)
       VALUES ('1001', '90001', 'entrega', '2026-10-12T18:05:00', 1, 'Grupo 05', '2026-10-12')`
    )
    await reminder(1, 'confirmado', 'CAJA BLANCA', '2026-10-16T20:00', '90001')
    await reminder(2, 'confirmado', 'TP grupal', '2026-10-20T20:00')
    await sql(`INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace) VALUES (1, 'practica', '90001', 'Vence el 16/10', '/x')`)

    const [caja, otro] = service.list()

    expect(caja).toMatchObject({
      materia: 'Calidad de Software',
      comisionId: '1001',
      practica: 'Actividad Práctica: CAJA BLANCA',
      practicaId: '90001',
      grupal: true,
      entregadaEl: '2026-10-12T18:05:00',
      propuesta: null,
      fuente: { tipo: 'practica', frase: 'Vence el 16/10', enlace: '/x' }
    })
    // Sin práctica enlazada no se sabe: no se ofrece "Lo entregó otro compañero" por el título.
    expect(otro).toMatchObject({ practica: null, grupal: false, fuente: null })
  })
})

describe('acciones', () => {
  it('cada una avisa al panel', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-16T20:00')
    await service.markDelivered(1)
    expect(estados()).toEqual({ 'TP 1': 'entregado' })
    expect(changes).toBe(1)
  })

  it('volver a activar uno descartado: confirmado, o vencido si la fecha ya pasó', async () => {
    await reminder(1, 'descartado', 'Futuro', '2026-10-20T20:00')
    await reminder(2, 'descartado', 'Pasado', '2026-10-01T20:00')
    await reminder(3, 'confirmado', 'Activo', '2026-10-20T20:00')

    await service.restore(1)
    await service.restore(2)
    await service.restore(3)

    expect(estados()).toEqual({ Futuro: 'confirmado', Pasado: 'vencido', Activo: 'confirmado' })
  })

  it('volver a activar uno dado por entregado por error', async () => {
    await reminder(1, 'confirmado', 'TP grupal', '2026-10-20T20:00')
    await service.markDelivered(1)

    await service.restore(1)

    expect(estados()).toEqual({ 'TP grupal': 'confirmado' })
  })

  it('editar uno vencido con una fecha por delante lo vuelve a confirmar', async () => {
    await reminder(1, 'vencido', 'TP 1', '2026-10-01T20:00')

    await service.edit(1, { titulo: 'TP 1', vence: '2026-10-21T20:00', comisionId: null, formato: 'PDF', notas: null })

    expect(service.list()[0]).toMatchObject({ estado: 'confirmado', vence: '2026-10-21T20:00', formato: 'PDF' })
  })

  it('uno nuevo nace confirmado, con su materia', async () => {
    await service.create({ titulo: 'Parcial', vence: '2026-11-04T19:00', comisionId: '1001', formato: null, notas: 'Unidades 1 a 3' })

    expect(service.list()).toMatchObject([{ titulo: 'Parcial', estado: 'confirmado', origen: 'manual', materia: 'Calidad de Software', notas: 'Unidades 1 a 3' }])
  })
})

describe('reminderData', () => {
  const ok = { titulo: ' TP 1 ', vence: '2026-10-21T20:00', comisionId: '1001', formato: '', notas: null }

  it('limpia los textos y deja en null lo vacío', () => {
    expect(reminderData(ok)).toEqual({ titulo: 'TP 1', vence: '2026-10-21T20:00', comisionId: '1001', formato: null, notas: null })
  })

  it('rechaza lo que no es lo esperado', () => {
    expect(() => reminderData(null)).toThrow()
    expect(() => reminderData({ ...ok, titulo: '  ' })).toThrow()
    expect(() => reminderData({ ...ok, vence: '21/10/2026' })).toThrow()
    expect(() => reminderData({ ...ok, vence: '2026-02-31T20:00' })).toThrow()
    expect(() => reminderData({ ...ok, vence: '2026-10-21T25:99' })).toThrow()
    expect(() => reminderData({ ...ok, comisionId: "1' OR 1=1" })).toThrow()
    expect(() => reminderData({ ...ok, notas: 'x'.repeat(501) })).toThrow()
    expect(() => reminderData({ ...ok, formato: 42 })).toThrow()
  })
})
