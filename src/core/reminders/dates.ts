/**
 * Detección de plazos en los textos de MIeL con reglas locales, sin servicios externos.
 * Una frase cuenta si habla de una entrega o un examen (o de una prórroga) y trae una
 * fecha escrita como 17/10, 17/10/2026 o 17 de octubre.
 */

export interface FoundDeadline {
  /** `aaaa-mm-ddThh:mm`; sin hora en el texto, 23:59. */
  vence: string
  /** La frase donde apareció, para mostrarla junto al recordatorio. */
  frase: string
  /** La frase habla de una entrega o un examen. */
  plazo: boolean
  /** La frase anuncia un cambio de fecha (prórroga, se posterga, pasa al...). */
  prorroga: boolean
  /** En una prórroga con dos fechas, la fecha de antes (`aaaa-mm-dd`). */
  anterior: string | null
}

const DEADLINE = /entreg|vence|vencimiento|fecha l[ií]mite|plazo|hasta el|parcial|recuperatorio|examen|evaluaci[oó]n|final\b|cierre|\btps?\b|trabajo pr[aá]ctico/i
const POSTPONE = /pr[oó]rroga|se extiende|se posterga|posterga|pasa (?:al|para el)|se corre|nueva fecha|se reprograma/i

/** ¿El texto habla de una entrega o un examen? Sirve también para los nombres de los eventos. */
export function mentionsDeadline(text: string): boolean {
  return DEADLINE.test(text)
}

const MONTHS = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto', 'septiembre', 'octubre', 'noviembre', 'diciembre']
const DATE = new RegExp(String.raw`\b(\d{1,2})(?:\/(\d{1,2})(?:\/(\d{2}|\d{4}))?|\s+de\s+(${MONTHS.join('|')}|setiembre)(?:\s+de\s+(\d{4}))?)\b`, 'gi')
const TIME = /\b(\d{1,2})(?:[:.](\d{2})\s*(?:hs?\.?|horas)?|\s*(?:hs?\.?|horas))(?![\d/])/i

const DAY = 24 * 60 * 60_000

/**
 * Plazos que aparecen en `text`. `written` es cuándo se escribió el texto: sirve para
 * deducir el año de las fechas que no lo dicen.
 */
export function findDeadlines(text: string, written: Date): FoundDeadline[] {
  const found: FoundDeadline[] = []
  for (const frase of sentences(text)) {
    const plazo = DEADLINE.test(frase)
    const prorroga = POSTPONE.test(frase)
    if (!plazo && !prorroga) continue

    const days = [...frase.matchAll(DATE)].map((m) => toDay(m, written)).filter((d): d is string => d !== null)
    if (days.length === 0) continue

    // En "pasa del 16/10 al 17/10" vale la última fecha; la primera es la de antes.
    const day = prorroga ? days[days.length - 1]! : days[0]!
    found.push({
      vence: `${day}T${time(frase)}`,
      frase,
      plazo,
      prorroga,
      anterior: prorroga && days.length > 1 ? days[0]! : null
    })
  }
  return found
}

function sentences(text: string): string[] {
  return text
    .split(/\n+|(?<=[.!?])\s+(?=[A-ZÁÉÍÓÚÑ¿¡])/)
    .map((s) => s.trim())
    .filter(Boolean)
}

function toDay(match: RegExpMatchArray, written: Date): string | null {
  const [, dayText, monthNumber, yearShortOrLong, monthName, yearOfName] = match
  const day = Number(dayText)
  const month = monthName ? (MONTHS.indexOf(monthName.toLowerCase().replace('setiembre', 'septiembre')) + 1) : Number(monthNumber)
  const yearText = yearShortOrLong ?? yearOfName
  if (!month || month > 12 || day < 1 || day > 31) return null

  let year = yearText ? Number(yearText.length === 2 ? `20${yearText}` : yearText) : written.getFullYear()
  // Sin año: si la fecha quedó más de un mes antes de cuando se escribió, es del año siguiente.
  if (!yearText && new Date(year, month - 1, day).getTime() < written.getTime() - 30 * DAY) year++

  const date = new Date(year, month - 1, day)
  if (date.getMonth() !== month - 1) return null // 31/02 y parecidos
  return `${year}-${pad(month)}-${pad(day)}`
}

function time(frase: string): string {
  // Se busca la hora fuera de las fechas, para no tomar "17/10" como las 17:10.
  const match = TIME.exec(frase.replace(DATE, ' '))
  const hour = match ? Number(match[1]) : NaN
  const minute = match?.[2] ? Number(match[2]) : 0
  return hour >= 0 && hour <= 23 && minute <= 59 ? `${pad(hour)}:${pad(minute)}` : '23:59'
}

function pad(n: number): string {
  return String(n).padStart(2, '0')
}
