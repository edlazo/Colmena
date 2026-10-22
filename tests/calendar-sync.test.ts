import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { CALENDAR_NAME, CalendarSync, eventFor } from '../src/core/calendar/calendar-sync'
import { GoogleCalendarClient, GoogleError, type EventoDeCalendario, type GoogleCalendarApi } from '../src/core/calendar/google-calendar'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

/**
 * Google Calendar de mentira: guarda calendarios y eventos en memoria y anota cada pedido. Como
 * Google, un evento borrado conserva su id: crearlo de nuevo da 409, y actualizarlo lo devuelve.
 */
class FakeGoogle implements GoogleCalendarApi {
  calendars = new Map<string, Map<string, EventoDeCalendario>>()
  cancelled = new Set<string>()
  calls: string[] = []
  private next = 1

  async createCalendar(nombre: string): Promise<string> {
    const id = `cal${this.next++}`
    this.calendars.set(id, new Map())
    this.calls.push(`crear calendario ${nombre}`)
    return id
  }

  async insertEvent(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void> {
    const events = this.events(calendarId)
    if (events.has(eventId) || this.cancelled.has(eventId)) throw new GoogleError(409, 'ya existe')
    events.set(eventId, evento)
    this.calls.push(`crear ${evento.summary}`)
  }

  async updateEvent(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void> {
    const events = this.events(calendarId)
    if (!events.has(eventId) && !this.cancelled.delete(eventId)) throw new GoogleError(404, 'no está')
    events.set(eventId, evento)
    this.calls.push(`cambiar ${evento.summary}`)
  }

  async deleteEvent(calendarId: string, eventId: string): Promise<void> {
    if (!this.events(calendarId).delete(eventId)) throw new GoogleError(410, 'ya se borró')
    this.cancelled.add(eventId)
    this.calls.push(`borrar ${eventId}`)
  }

  async deleteCalendar(calendarId: string): Promise<void> {
    if (!this.calendars.delete(calendarId)) throw new GoogleError(404, 'no hay calendario')
    this.calls.push('borrar calendario')
  }

  private events(calendarId: string): Map<string, EventoDeCalendario> {
    const events = this.calendars.get(calendarId)
    if (!events) throw new GoogleError(404, 'no hay calendario')
    return events
  }

  summaries(): string[] {
    return [...this.calendars.values()].flatMap((events) => [...events.values()].map((e) => e.summary))
  }
}

let db: AppDatabase
let google: FakeGoogle
let sync: CalendarSync
/** El id del calendario, que en la app va junto al permiso de Google. */
let calendarId: string | null

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))
const reminder = (id: number, estado: string, titulo: string, vence: string) =>
  sql(
    `INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, formato, creado_el, cambio_el)
     VALUES (?, 'miel', ?, ?, ?, '1001', 'PDF', '2026-10-01T10:00', '2026-10-01T10:00')`,
    [id, estado, titulo, vence]
  )

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  google = new FakeGoogle()
  calendarId = null
  const calendarIds = { get: async () => calendarId, set: async (id: string | null) => void (calendarId = id) }
  sync = new CalendarSync(db, google, calendarIds, 'America/Argentina/Buenos_Aires')
  await sql(
    `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el)
     VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1, 0, 0, NULL)`
  )
})

describe('el evento de una entrega', () => {
  it('termina a la hora de la entrega y avisa a 3 días, 1 día y 3 horas', () => {
    const evento = eventFor({ titulo: 'TP 1', vence: '2026-10-24T00:10', materia: 'Álgebra', formato: 'PDF' }, 'America/Argentina/Buenos_Aires')

    expect(evento.start).toEqual({ dateTime: '2026-10-23T23:40:00', timeZone: 'America/Argentina/Buenos_Aires' })
    expect(evento.end).toEqual({ dateTime: '2026-10-24T00:10:00', timeZone: 'America/Argentina/Buenos_Aires' })
    // Empieza 30 minutos antes: cada alarma se corre lo mismo para caer a esa distancia de la entrega.
    expect(evento.reminders.overrides.map((o) => o.minutes)).toEqual([3 * 24 * 60 + 30, 24 * 60 + 30, 3 * 60 + 30])
    expect(evento.description).toBe('Álgebra\nFormato: PDF\nLo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.')
  })
})

describe('sincronizar con Google Calendar', () => {
  it('crea el calendario "Colmena" una vez y un evento por cada confirmado o vencido', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await reminder(2, 'vencido', 'TP 0', '2026-10-01T23:59')
    await reminder(3, 'por_verificar', 'Parcial', '2026-10-30T19:00')
    await reminder(4, 'entregado', 'TP viejo', '2026-09-20T23:59')

    await sync.run()
    await sync.run()

    expect(google.calls).toEqual([`crear calendario ${CALENDAR_NAME}`, 'crear TP 1', 'crear TP 0'])
  })

  it('las notas del recordatorio no salen de la PC', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sql(`UPDATE recordatorios SET notas = 'pedirle el resumen a Ana' WHERE id = 1`)

    await sync.run()

    expect(JSON.stringify([...google.calendars.get('cal1')!.values()])).not.toContain('Ana')
  })

  it('si cambia la fecha, cambia el evento; lo igual no se vuelve a mandar', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    await sql(`UPDATE recordatorios SET vence = '2026-10-27T23:59' WHERE id = 1`)

    await sync.run()

    expect(google.calls.slice(2)).toEqual(['cambiar TP 1'])
    expect([...google.calendars.get('cal1')!.values()][0]!.end.dateTime).toBe('2026-10-27T23:59:00')
  })

  it('lo entregado, descartado o borrado sale del calendario', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await reminder(2, 'confirmado', 'TP 2', '2026-10-25T23:59')
    await reminder(3, 'confirmado', 'TP 3', '2026-10-26T23:59')
    await sync.run()

    await sql(`UPDATE recordatorios SET estado = 'entregado' WHERE id = 1`)
    await sql(`UPDATE recordatorios SET estado = 'descartado' WHERE id = 2`)
    await sql('DELETE FROM recordatorios WHERE id = 3')
    await sync.run()

    expect(google.summaries()).toEqual([])
    expect(db.all('SELECT * FROM calendario_eventos')).toEqual([])
  })

  it('un evento que alguien borró en Google se crea de nuevo cuando hace falta cambiarlo', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    google.calendars.get('cal1')!.clear()
    await sql(`UPDATE recordatorios SET titulo = 'TP 1 (corregido)' WHERE id = 1`)

    await sync.run()

    expect(google.summaries()).toEqual(['TP 1 (corregido)'])
  })

  it('si alguien borró el calendario "Colmena", lo arma de nuevo con todos los eventos', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    google.calendars.clear()
    await reminder(2, 'confirmado', 'TP 2', '2026-10-25T23:59')

    await sync.run()

    expect(google.calendars.size).toBe(1)
    expect(google.summaries().sort()).toEqual(['TP 1', 'TP 2'])
  })

  it('un error de Google que no es "no está" corta la vuelta sin perder lo ya hecho', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await reminder(2, 'confirmado', 'TP 2', '2026-10-25T23:59')
    const insert = google.insertEvent.bind(google)
    let count = 0
    google.insertEvent = async (c, id, e) => {
      if (++count === 2) throw new GoogleError(401, 'el permiso venció')
      return insert(c, id, e)
    }

    await expect(sync.run()).rejects.toMatchObject({ status: 401 })
    expect(db.all('SELECT recordatorio_id FROM calendario_eventos')).toEqual([{ recordatorio_id: 1 }])
  })

  it('un evento que Google rechaza no frena a los demás: se avisa y se reintenta en la vuelta siguiente', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await reminder(2, 'confirmado', 'TP 2', '2026-10-25T23:59')
    await reminder(3, 'confirmado', 'TP 3', '2026-10-26T23:59')
    const insert = google.insertEvent.bind(google)
    let rejecting = true
    google.insertEvent = async (c, id, e) => {
      if (rejecting && e.summary === 'TP 2') throw new GoogleError(400, 'evento inválido')
      return insert(c, id, e)
    }

    await expect(sync.run()).rejects.toThrow(/no aceptó un evento: TP 2/)
    expect(google.summaries()).toEqual(['TP 1', 'TP 3'])

    rejecting = false
    await sync.run()
    expect(google.summaries()).toEqual(['TP 1', 'TP 3', 'TP 2'])
  })

  it('si la app se cerró antes de anotar el evento, la vuelta siguiente no lo duplica', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    await sql('DELETE FROM calendario_eventos')

    await sync.run()

    expect(google.summaries()).toEqual(['TP 1'])
    expect(google.calls.slice(2)).toEqual(['cambiar TP 1'])
  })

  it('lo que se sacó del calendario y vuelve a hacer falta reaparece con el mismo evento', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    await sql(`UPDATE recordatorios SET estado = 'descartado' WHERE id = 1`)
    await sync.run()
    await sql(`UPDATE recordatorios SET estado = 'confirmado' WHERE id = 1`)

    await sync.run()

    expect(google.summaries()).toEqual(['TP 1'])
  })

  it('escribe la base una sola vez por vuelta, no una por evento', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    await reminder(2, 'confirmado', 'TP 2', '2026-10-25T23:59')
    await reminder(3, 'confirmado', 'TP 3', '2026-10-26T23:59')
    const write = vi.spyOn(db, 'write')

    await sync.run()

    expect(write).toHaveBeenCalledTimes(1)
  })

  it('al desconectar, borra el calendario entero de Google y cuenta cero entregas', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()
    expect(sync.count()).toBe(1)

    await sync.remove()
    // Si ya lo habían borrado en Google, igual queda desconectado.
    await sync.remove()

    expect(google.calendars.size).toBe(0)
    expect(calendarId).toBeNull()
    expect(sync.count()).toBe(0)
  })

  it('al desconectar la cuenta, se olvida el calendario y sus eventos', async () => {
    await reminder(1, 'confirmado', 'TP 1', '2026-10-24T23:59')
    await sync.run()

    await sync.forget()
    await sync.run()

    expect(google.calls.filter((c) => c.startsWith('crear calendario'))).toHaveLength(2)
  })
})

describe('el cliente de Google Calendar', () => {
  it('manda el permiso y los datos como pide la API, y el error con su estado', async () => {
    const asked: { url: string; method: string; auth: string; body?: string }[] = []
    const client = new GoogleCalendarClient(
      async () => 'token-de-prueba',
      async (url, init) => {
        asked.push({ url, method: init.method, auth: init.headers['Authorization']!, body: init.body })
        if (init.method === 'DELETE') return { ok: true, status: 204, json: async () => undefined }
        if (url.endsWith('/events/ev%201')) return { ok: false, status: 401, json: async () => ({}) }
        return { ok: true, status: 200, json: async () => ({ id: 'nuevo' }) }
      }
    )

    expect(await client.createCalendar('Colmena', 'America/Argentina/Buenos_Aires')).toBe('nuevo')
    await client.deleteEvent('a@group.calendar.google.com', 'ev1')
    const evento = eventFor({ titulo: 'x', vence: '2026-10-24T23:59', materia: null, formato: null }, 'UTC')
    await client.insertEvent('a@group.calendar.google.com', 'colmena7', evento)
    await expect(client.updateEvent('a@group.calendar.google.com', 'ev 1', evento)).rejects.toMatchObject({ status: 401 })

    expect(asked[0]).toEqual({
      url: 'https://www.googleapis.com/calendar/v3/calendars',
      method: 'POST',
      auth: 'Bearer token-de-prueba',
      body: '{"summary":"Colmena","timeZone":"America/Argentina/Buenos_Aires"}'
    })
    expect(asked[1]!.url).toBe('https://www.googleapis.com/calendar/v3/calendars/a%40group.calendar.google.com/events/ev1')
    // El id del evento lo pone Colmena: crearlo dos veces no lo duplica.
    expect(JSON.parse(asked[2]!.body!)).toMatchObject({ id: 'colmena7', status: 'confirmed' })
  })
})
