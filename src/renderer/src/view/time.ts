/**
 * Fechas y cuentas regresivas tal como las muestra la interfaz. Los vencimientos llegan como
 * `aaaa-mm-ddThh:mm` en hora local (sin zona), igual que los guarda la app.
 */

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

const WEEKDAYS = ['Dom', 'Lun', 'Mar', 'Mié', 'Jue', 'Vie', 'Sáb']
const WEEKDAYS_LONG = ['domingo', 'lunes', 'martes', 'miércoles', 'jueves', 'viernes', 'sábado']
const MONTHS = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto', 'septiembre', 'octubre', 'noviembre', 'diciembre']

export type Urgency = 'danger' | 'warn' | 'neutral' | 'past'

/** `aaaa-mm-ddThh:mm[:ss]` en hora local. */
export function parseLocal(stamp: string): Date {
  const [day, time = '00:00'] = stamp.split('T')
  const [y, mo, d] = day!.split('-').map(Number)
  const [h, mi] = time.split(':').map(Number)
  return new Date(y!, mo! - 1, d!, h ?? 0, mi ?? 0)
}

const pad = (n: number) => String(n).padStart(2, '0')
const clock = (date: Date) => `${pad(date.getHours())}:${pad(date.getMinutes())}`
const startOfDay = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate())
/** Días de calendario entre las dos fechas, sin importar la hora. */
export const daysBetween = (from: Date, to: Date) => Math.round((startOfDay(to).getTime() - startOfDay(from).getTime()) / DAY)

/** Qué tan urgente es: menos de un día, peligro; hasta tres, atención. */
export function urgency(vence: string, now: Date): Urgency {
  const left = parseLocal(vence).getTime() - now.getTime()
  if (left < 0) return 'past'
  if (left < DAY) return 'danger'
  if (left <= 3 * DAY) return 'warn'
  return 'neutral'
}

/** Cuenta regresiva corta: "en 20 min", "hoy 23:30", "mañana 08:00", "en 2 días", "venció". */
export function countdown(vence: string, now: Date): string {
  const date = parseLocal(vence)
  const left = date.getTime() - now.getTime()
  if (left < 0) return 'venció'
  if (left < HOUR) return `en ${Math.max(1, Math.round(left / MINUTE))} min`
  const days = daysBetween(now, date)
  if (days === 0) return `hoy ${clock(date)}`
  if (days === 1) return `mañana ${clock(date)}`
  return `en ${days} días`
}

/** Lo que va adentro del hexágono de la próxima entrega: el número grande y la fecha. */
export function hexCountdown(vence: string, now: Date): { big: string; small: string } {
  const date = parseLocal(vence)
  const left = Math.max(0, date.getTime() - now.getTime())
  const days = daysBetween(now, date)
  const small = days === 0 ? `hoy ${clock(date)}` : days === 1 ? `mañana ${clock(date)}` : `${WEEKDAYS[date.getDay()]!.toLowerCase()} ${pad(date.getDate())}/${pad(date.getMonth() + 1)}`
  if (left < HOUR) return { big: `${Math.max(1, Math.round(left / MINUTE))} min`, small }
  if (left < DAY) return { big: `${Math.floor(left / HOUR)} h`, small }
  return { big: days === 1 ? '1 día' : `${days} días`, small }
}

/** Columna de fecha de una lista: "Hoy" / "Mañana" / "Jue 16" arriba y la hora abajo. */
export function dayAndTime(vence: string, now: Date): { dia: string; hora: string } {
  const date = parseLocal(vence)
  const days = daysBetween(now, date)
  const dia = days === 0 ? 'Hoy' : days === 1 ? 'Mañana' : `${WEEKDAYS[date.getDay()]} ${date.getDate()}`
  return { dia, hora: clock(date) }
}

/** "viernes 24/10 a las 20:00". */
export function longDate(vence: string): string {
  const date = parseLocal(vence)
  return `${WEEKDAYS_LONG[date.getDay()]} ${pad(date.getDate())}/${pad(date.getMonth() + 1)} a las ${clock(date)}`
}

/** "jue 16/10 23:59", para mostrar dos fechas una al lado de la otra. */
export function shortDate(vence: string): string {
  const date = parseLocal(vence)
  return `${WEEKDAYS[date.getDay()]!.toLowerCase()} ${pad(date.getDate())}/${pad(date.getMonth() + 1)} ${clock(date)}`
}

/** "Martes 14 de octubre". */
export function today(now: Date): string {
  const day = WEEKDAYS_LONG[now.getDay()]!
  return `${day[0]!.toUpperCase()}${day.slice(1)} ${now.getDate()} de ${MONTHS[now.getMonth()]}`
}

export function greeting(now: Date): string {
  const hour = now.getHours()
  if (hour >= 5 && hour < 13) return 'Buenos días'
  if (hour >= 13 && hour < 20) return 'Buenas tardes'
  return 'Buenas noches'
}

/** Momento (ISO) para una frase: "hoy a las 15:02", "ayer a las 23:58", "el lunes 19/10 a las 09:12". */
export function momentAt(isoStamp: string, now: Date): string {
  const date = new Date(isoStamp)
  const days = daysBetween(date, now)
  if (days === 0) return `hoy a las ${clock(date)}`
  if (days === 1) return `ayer a las ${clock(date)}`
  return `el ${WEEKDAYS_LONG[date.getDay()]} ${pad(date.getDate())}/${pad(date.getMonth() + 1)} a las ${clock(date)}`
}

/** Momento (ISO) relativo a hoy: "13:47", "ayer 23:58", "lun 12/10". */
export function seenAt(isoStamp: string, now: Date): string {
  const date = new Date(isoStamp)
  const days = daysBetween(date, now)
  if (days === 0) return clock(date)
  if (days === 1) return `ayer ${clock(date)}`
  return `${WEEKDAYS[date.getDay()]!.toLowerCase()} ${pad(date.getDate())}/${pad(date.getMonth() + 1)}`
}
