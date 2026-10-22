const API = 'https://www.googleapis.com/calendar/v3'

/** Un evento de Google Calendar, con lo que Colmena le carga. Las fechas, como `aaaa-mm-ddThh:mm:ss` en `timeZone`. */
export interface EventoDeCalendario {
  summary: string
  description: string
  start: { dateTime: string; timeZone: string }
  end: { dateTime: string; timeZone: string }
  reminders: { useDefault: false; overrides: { method: 'popup'; minutes: number }[] }
  /** Siempre `confirmed`: así, actualizar un evento que alguien borró en Google lo vuelve a mostrar. */
  status: 'confirmed'
}

/** Google respondió con un error. 401: el permiso venció o se quitó; 404: no está lo que se pidió. */
export class GoogleError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'GoogleError'
    this.status = status
  }
}

/** Lo que Colmena hace en Google Calendar: solo con su propio calendario, por el permiso `calendar.app.created`. */
export interface GoogleCalendarApi {
  /** Crea un calendario y devuelve su id. */
  createCalendar(nombre: string, timeZone: string): Promise<string>
  /** Crea un evento con el id que se le da. Si ese id ya existe, Google responde 409. */
  insertEvent(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void>
  /** Reemplaza un evento que creó Colmena. */
  updateEvent(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void>
  deleteEvent(calendarId: string, eventId: string): Promise<void>
  /** Borra un calendario que creó Colmena, con todos sus eventos. */
  deleteCalendar(calendarId: string): Promise<void>
}

type FetchFn = (url: string, init: { method: string; headers: Record<string, string>; body?: string }) => Promise<{
  ok: boolean
  status: number
  json(): Promise<unknown>
}>

/** La API de Google Calendar por HTTP. `accessToken` da un permiso vigente; lo maneja quien conecta la cuenta. */
export class GoogleCalendarClient implements GoogleCalendarApi {
  private readonly accessToken: () => Promise<string>
  private readonly fetchFn: FetchFn

  constructor(accessToken: () => Promise<string>, fetchFn: FetchFn = fetch) {
    this.accessToken = accessToken
    this.fetchFn = fetchFn
  }

  async createCalendar(nombre: string, timeZone: string): Promise<string> {
    const calendar = await this.call<{ id: string }>('POST', '/calendars', { summary: nombre, timeZone })
    return calendar.id
  }

  async insertEvent(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void> {
    await this.call('POST', `/calendars/${encodeURIComponent(calendarId)}/events`, { ...evento, id: eventId })
  }

  async updateEvent(calendarId: string, eventId: string, evento: EventoDeCalendario): Promise<void> {
    await this.call('PUT', `/calendars/${encodeURIComponent(calendarId)}/events/${encodeURIComponent(eventId)}`, evento)
  }

  async deleteEvent(calendarId: string, eventId: string): Promise<void> {
    await this.call('DELETE', `/calendars/${encodeURIComponent(calendarId)}/events/${encodeURIComponent(eventId)}`)
  }

  async deleteCalendar(calendarId: string): Promise<void> {
    await this.call('DELETE', `/calendars/${encodeURIComponent(calendarId)}`)
  }

  private async call<T>(method: string, path: string, body?: unknown): Promise<T> {
    const res = await this.fetchFn(`${API}${path}`, {
      method,
      headers: { Authorization: `Bearer ${await this.accessToken()}`, 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body)
    })
    if (!res.ok) throw new GoogleError(res.status, `Google Calendar respondió ${res.status} a ${method} ${path}`)
    // Borrar responde 204, sin cuerpo.
    return (res.status === 204 ? undefined : await res.json()) as T
  }
}
