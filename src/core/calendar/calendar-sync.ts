import type { AppDatabase, Writer } from '../db/database'
import { DUE_WARNINGS } from '../notifications/planner'
import { GoogleError, type EventoDeCalendario, type GoogleCalendarApi } from './google-calendar'

/** El nombre del calendario que crea Colmena en la cuenta de Google. */
export const CALENDAR_NAME = 'Colmena'

/**
 * Los eventos empiezan media hora antes de la entrega y terminan justo a esa hora: en el
 * calendario se ve hasta cuándo hay tiempo. Las alarmas se corren lo mismo para caer a 3 días,
 * 1 día y 3 horas de la entrega, como los avisos de Windows.
 */
const LEAD_MINUTES = 30

/**
 * Lo que va a Google de un recordatorio. `vence` es `aaaa-mm-ddThh:mm` en hora local. Las notas
 * no van: lo que la persona escribe en la app queda en la PC.
 */
export interface EntregaEnCalendario {
  titulo: string
  vence: string
  materia: string | null
  formato: string | null
}

/** Solo los confirmados y los vencidos: los por verificar todavía no son seguros. */
interface ReminderRow extends EntregaEnCalendario {
  [column: string]: string | number | null
  id: number
}

interface StoredEvent {
  [column: string]: string | number | null
  recordatorio_id: number
  evento_id: string
  firma: string
}

/** Google ya no tiene el calendario "Colmena": alguien lo borró. */
class CalendarGoneError extends Error {}

const pad = (n: number) => String(n).padStart(2, '0')

/**
 * El id del evento en Google sale del recordatorio: crearlo dos veces (por ejemplo, si la app se
 * cerró antes de anotarlo) no lo duplica. Google pide letras de la a a la v y números.
 */
export const eventIdFor = (recordatorioId: number) => `colmena${recordatorioId}`

/** Un error que no es de un evento en particular (permiso, cuota, Google caído o sin red): frena la vuelta. */
const stopsEverything = (err: unknown) =>
  !(err instanceof GoogleError) || err.status === 401 || err.status === 403 || err.status === 429 || err.status >= 500

/** `aaaa-mm-ddThh:mm` en hora local, corrido `minutes` minutos, como `aaaa-mm-ddThh:mm:00`. */
function shift(stamp: string, minutes: number): string {
  const [y, mo, d, h, mi] = stamp.split(/[-T:]/).map(Number)
  const date = new Date(y!, mo! - 1, d!, h!, mi! + minutes)
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}:00`
}

/** El evento de una entrega: termina a la hora en que vence y avisa a 3 días, 1 día y 3 horas. */
export function eventFor(r: EntregaEnCalendario, timeZone: string): EventoDeCalendario {
  const description = [
    r.materia,
    r.formato && `Formato: ${r.formato}`,
    'Lo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.'
  ].filter(Boolean)
  return {
    summary: r.titulo,
    description: description.join('\n'),
    start: { dateTime: shift(r.vence, -LEAD_MINUTES), timeZone },
    end: { dateTime: shift(r.vence, 0), timeZone },
    reminders: {
      useDefault: false,
      overrides: [...DUE_WARNINGS].reverse().map((w) => ({ method: 'popup' as const, minutes: w.before / 60_000 + LEAD_MINUTES }))
    },
    status: 'confirmed'
  }
}

/**
 * Dónde queda el id del calendario "Colmena": junto al permiso de Google, no en la base. Así, si
 * se borra la base (cerrar sesión, entrar con otro usuario), igual se sabe qué calendario borrar.
 */
export interface CalendarIdStore {
  get(): Promise<string | null>
  set(id: string | null): Promise<void>
}

/**
 * Lleva los recordatorios al calendario "Colmena" de Google: un evento por entrega confirmada,
 * que se actualiza si cambia y se borra cuando ya no va (se entregó, se descartó o se borró).
 * Lo que ya está igual en Google no se vuelve a mandar.
 */
export class CalendarSync {
  private readonly db: AppDatabase
  private readonly api: GoogleCalendarApi
  private readonly calendarIds: CalendarIdStore
  private readonly timeZone: string

  constructor(db: AppDatabase, api: GoogleCalendarApi, calendarIds: CalendarIdStore, timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone) {
    this.db = db
    this.api = api
    this.calendarIds = calendarIds
    this.timeZone = timeZone
  }

  async run(): Promise<void> {
    try {
      await this.syncInto(await this.calendar())
    } catch (err) {
      if (!(err instanceof CalendarGoneError)) throw err
      // Se arma de nuevo, con todos sus eventos.
      await this.forget()
      await this.syncInto(await this.calendar())
    }
  }

  /** Cuántas entregas hay cargadas en el calendario. */
  count(): number {
    return this.db.get<{ n: number }>('SELECT COUNT(*) AS n FROM calendario_eventos')?.n ?? 0
  }

  /** Al desconectar: borra de Google el calendario "Colmena" entero, con sus avisos, y se olvida de él. */
  async remove(): Promise<void> {
    const calendarId = await this.calendarIds.get()
    if (calendarId) await this.ignoringMissing(() => this.api.deleteCalendar(calendarId))
    await this.forget()
  }

  /** Se olvida del calendario y sus eventos, sin tocar Google. */
  async forget(): Promise<void> {
    await this.db.write((db) => db.run('DELETE FROM calendario_eventos'))
    await this.calendarIds.set(null)
  }

  private async calendar(): Promise<string> {
    const saved = await this.calendarIds.get()
    if (saved) return saved
    const id = await this.api.createCalendar(CALENDAR_NAME, this.timeZone)
    await this.calendarIds.set(id)
    return id
  }

  private async syncInto(calendarId: string): Promise<void> {
    const wanted = new Map(
      this.db
        .all<ReminderRow>(
          `SELECT r.id, r.titulo, r.vence, c.nombre AS materia, r.formato
           FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
           WHERE r.estado IN ('confirmado', 'vencido')`
        )
        .map((r) => [r.id, r])
    )
    const stored = new Map(this.db.all<StoredEvent>('SELECT recordatorio_id, evento_id, firma FROM calendario_eventos').map((e) => [e.recordatorio_id, e]))

    // Lo hecho en Google se anota todo junto al final, en una sola escritura de la base.
    const done: ((db: Writer) => void)[] = []
    // Un evento que Google rechaza no frena a los demás: se sigue, y al final se avisa cuáles fallaron.
    const failed: string[] = []
    const each = async (nombre: string, action: () => Promise<void>) => {
      try {
        await action()
      } catch (err) {
        if (stopsEverything(err)) throw err
        failed.push(`${nombre} (${(err as Error).message})`)
      }
    }

    try {
      for (const [id, event] of stored) {
        if (wanted.has(id)) continue
        await each(`evento ${event.evento_id}`, async () => {
          await this.ignoringMissing(() => this.api.deleteEvent(calendarId, event.evento_id))
          done.push((db) => db.run('DELETE FROM calendario_eventos WHERE recordatorio_id = ?', [id]))
        })
      }

      for (const [id, reminder] of wanted) {
        const evento = eventFor(reminder, this.timeZone)
        const firma = JSON.stringify(evento)
        const previous = stored.get(id)
        if (previous?.firma === firma) continue

        await each(reminder.titulo, async () => {
          const eventId = previous?.evento_id ?? eventIdFor(id)
          // Si alguien borró el evento en Google, se crea de nuevo.
          const updated = previous && (await this.ignoringMissing(() => this.api.updateEvent(calendarId, eventId, evento)))
          if (!updated) await this.insert(calendarId, eventId, evento)
          done.push((db) =>
            db.run('INSERT OR REPLACE INTO calendario_eventos (recordatorio_id, evento_id, firma) VALUES (?, ?, ?)', [id, eventId, firma])
          )
        })
      }
    } finally {
      if (done.length > 0) await this.db.write((db) => done.forEach((change) => change(db)))
    }
    if (failed.length > 0) {
      throw new Error(`Google Calendar no aceptó ${failed.length === 1 ? 'un evento' : `${failed.length} eventos`}: ${failed.join('; ')}`)
    }
  }

  private async insert(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void> {
    try {
      await this.api.insertEvent(calendarId, eventId, evento)
    } catch (err) {
      // No se puede crear un evento en un calendario que no está: lo borraron.
      if (err instanceof GoogleError && err.status === 404) throw new CalendarGoneError()
      // Ya existe: se creó en una vuelta que se cortó antes de anotarlo, o se borró y se vuelve a necesitar.
      if (err instanceof GoogleError && err.status === 409) return this.api.updateEvent(calendarId, eventId, evento)
      throw err
    }
  }

  /** Corre la acción; si Google dice que lo que se toca ya no está (404 o 410), devuelve `false` en vez de fallar. */
  private async ignoringMissing(action: () => Promise<void>): Promise<boolean> {
    try {
      await action()
      return true
    } catch (err) {
      if (err instanceof GoogleError && (err.status === 404 || err.status === 410)) return false
      throw err
    }
  }
}
