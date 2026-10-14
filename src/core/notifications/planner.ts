import type { AppDatabase } from '../db/database'
import { isTeacher } from '../miel/pages'
import type { NotificationDraft } from './store'

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

/** Avisos antes de una entrega confirmada: el más urgente que ya corresponda. */
export const DUE_WARNINGS = [
  { key: '3h', before: 3 * HOUR },
  { key: '1d', before: DAY },
  { key: '3d', before: 3 * DAY }
] as const

/** Las novedades se buscan en la última semana: más atrás ya no es un aviso útil. */
const NEWS_WINDOW = 7 * DAY

const WEEKDAYS = ['domingo', 'lunes', 'martes', 'miércoles', 'jueves', 'viernes', 'sábado']

/**
 * Decide qué avisar a partir de lo que hay en la base. No guarda nada: las claves de los
 * borradores permiten que el historial descarte lo que ya se avisó.
 */
export class NotificationPlanner {
  private readonly db: AppDatabase
  private readonly now: () => Date

  constructor(db: AppDatabase, now: () => Date = () => new Date()) {
    this.db = db
    this.now = now
  }

  /** Novedades que la app vio desde `since` (ISO): fechas detectadas, prórrogas, prácticas, docentes y correcciones. */
  news(since: string): NotificationDraft[] {
    const from = new Date(Math.max(new Date(since).getTime(), this.now().getTime() - NEWS_WINDOW))
    const iso = from.toISOString()
    const local = localStamp(from)
    return [
      ...this.detected(local),
      ...this.postponed(local),
      ...this.newPractices(iso),
      ...this.teachers(iso),
      ...this.corrections(iso)
    ]
  }

  /** Para cada entrega confirmada, el aviso más urgente que ya corresponde (3 días, 1 día o 3 horas antes). */
  dueSoon(): NotificationDraft[] {
    const now = this.now()
    const drafts: NotificationDraft[] = []
    for (const r of this.db.all<{ id: number; titulo: string; vence: string; materia: string | null; enlace: string | null }>(
      `SELECT r.id, r.titulo, r.vence, c.nombre AS materia,
              CASE WHEN r.practica_id IS NOT NULL AND r.comision_id IS NOT NULL
                   THEN '/portafolio/entregas/comision/' || r.comision_id || '/id/' || r.practica_id END AS enlace
       FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
       WHERE r.estado = 'confirmado' AND r.vence > ?`,
      [localStamp(now)]
    )) {
      const vence = parseLocal(r.vence)
      const left = vence.getTime() - now.getTime()
      const warning = DUE_WARNINGS.find((w) => left <= w.before)
      if (!warning) continue
      const materia = r.materia ? `${r.materia}. ` : ''
      drafts.push({
        clave: `entrega:${r.id}:${warning.key}:${r.vence}`,
        tipo: 'entrega',
        titulo: dueTitle(r.titulo, vence, now),
        // Con la práctica enlazada se sabe si se entregó: confirmado quiere decir que todavía no.
        cuerpo: `${materia}Cierra el ${longDate(vence)}.${r.enlace ? ' Todavía no figura entregada.' : ''}`,
        materia: r.materia,
        enlace: r.enlace
      })
    }
    return drafts
  }

  private detected(since: string): NotificationDraft[] {
    return this.db
      .all<{ id: number; titulo: string; vence: string; materia: string | null; enlace: string | null }>(
        `SELECT r.id, r.titulo, r.vence, c.nombre AS materia,
                (SELECT f.enlace FROM recordatorio_fuentes f WHERE f.recordatorio_id = r.id ORDER BY f.rowid LIMIT 1) AS enlace
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.origen = 'miel' AND r.estado = 'por_verificar' AND r.creado_el >= ? AND r.vence > ?`,
        [since, localStamp(this.now())]
      )
      .map((r) => ({
        clave: `recordatorio:${r.id}`,
        tipo: 'recordatorio' as const,
        titulo: `${r.titulo} cierra el ${shortDate(parseLocal(r.vence))}`,
        cuerpo: `${r.materia ? `${r.materia}. ` : ''}Verificalo en Colmena para recibir avisos.`,
        enlace: r.enlace,
        materia: r.materia
      }))
  }

  private postponed(since: string): NotificationDraft[] {
    return this.db
      .all<{ id: number; titulo: string; vence: string; propuesta: string; materia: string | null }>(
        `SELECT r.id, r.titulo, r.vence, r.propuesta_vence AS propuesta, c.nombre AS materia
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.propuesta_vence IS NOT NULL AND r.cambio_el >= ? AND r.estado IN ('por_verificar', 'confirmado', 'vencido')`,
        [since]
      )
      .map((r) => ({
        clave: `prorroga:${r.id}:${r.propuesta}`,
        tipo: 'prorroga' as const,
        titulo: `${r.titulo}: ${dayMonth(parseLocal(r.vence))} → ${dayMonth(parseLocal(r.propuesta))}`,
        cuerpo: `${r.materia ? `${r.materia}. ` : ''}Posible prórroga: aceptala o ignorala en Colmena.`,
        enlace: null,
        materia: r.materia
      }))
  }

  private newPractices(since: string): NotificationDraft[] {
    return this.db
      .all<{ id: string; comision_id: string; nombre: string; vencimiento: string | null; materia: string }>(
        `SELECT p.id, p.comision_id, p.nombre, p.vencimiento, c.nombre AS materia
         FROM practicas p JOIN comisiones c ON c.id = p.comision_id
         WHERE p.id <> '0' AND p.previo = 0 AND p.visto_el >= ?`,
        [since]
      )
      .map((p) => ({
        clave: `practica:${p.comision_id}:${p.id}`,
        tipo: 'practica' as const,
        titulo: `Práctica nueva: ${p.nombre}`,
        cuerpo: p.vencimiento && /^\d{4}-\d{2}-\d{2}/.test(p.vencimiento) ? `${p.materia}. Cierra el ${longDate(parseLocal(p.vencimiento))}.` : `${p.materia}.`,
        enlace: `/portafolio/entregas/comision/${p.comision_id}/id/${p.id}`
      }))
  }

  private teachers(since: string): NotificationDraft[] {
    const messages = this.db
      .all<{ id: string; comision_id: string; asunto: string; remitente: string; rol: string | null; materia: string }>(
        `SELECT m.id, m.comision_id, m.asunto, m.remitente, m.rol, c.nombre AS materia
         FROM mensajes m JOIN comisiones c ON c.id = m.comision_id
         WHERE m.previo = 0 AND m.visto_el >= ?`,
        [since]
      )
      // Sin abrir no se sabe el rol: casi todos los mensajes son de docentes, así que se avisa igual.
      .filter((m) => m.rol === null || isTeacher(m.rol))
      .map((m) => ({
        clave: `mensaje:${m.id}`,
        tipo: 'docente' as const,
        titulo: m.rol ? `${m.remitente}, ${m.rol}` : m.remitente,
        cuerpo: `${m.asunto}. ${m.materia}.`,
        enlace: `/mensajeria/verEntrada/comision/${m.comision_id}/pag/1/from/entrada/id/${m.id}`,
        materia: m.materia
      }))

    const posts = this.db
      .all<{ id: string; tema_id: string; comision_id: string; titulo: string; autor: string; materia: string }>(
        `SELECT p.id, p.tema_id, t.comision_id, t.titulo, p.autor, c.nombre AS materia
         FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id JOIN comisiones c ON c.id = t.comision_id
         WHERE p.visto_el >= ?`,
        [since]
      )
      .map((p) => ({
        clave: `foro:${p.id}`,
        tipo: 'docente' as const,
        titulo: `${p.autor}, en el foro`,
        cuerpo: `${p.titulo}. ${p.materia}.`,
        enlace: `/forov2/mensajes/comision/${p.comision_id}/tema/${p.tema_id}`,
        materia: p.materia
      }))

    return [...messages, ...posts]
  }

  private corrections(since: string): NotificationDraft[] {
    return this.db
      .all<{ id: string; comision_id: string; nombre: string; estado: string | null; nota: string | null; materia: string }>(
        `SELECT p.id, p.comision_id, p.nombre, p.estado, p.nota, c.nombre AS materia
         FROM practicas p JOIN comisiones c ON c.id = p.comision_id
         WHERE p.id <> '0' AND p.correccion IS NOT NULL AND p.cambio_el >= ? AND p.cambio_el > p.visto_el`,
        [since]
      )
      .map((p) => {
        const result = [p.estado, p.nota ? `nota ${p.nota}` : null].filter(Boolean).join(', ')
        return {
          clave: `correccion:${p.comision_id}:${p.id}:${p.estado ?? ''}:${p.nota ?? ''}`,
          tipo: 'correccion' as const,
          titulo: result ? `${p.nombre}: ${result}` : `Corrección de ${p.nombre}`,
          cuerpo: `${p.materia}.`,
          enlace: `/portafolio/entregas/comision/${p.comision_id}/id/${p.id}`,
          materia: p.materia
        }
      })
  }
}

function dueTitle(titulo: string, vence: Date, now: Date): string {
  const left = vence.getTime() - now.getTime()
  if (left <= 3 * HOUR) {
    const hours = Math.floor(left / HOUR)
    return hours >= 1 ? `Quedan ${hours === 1 ? '1 hora' : `${hours} horas`}: ${titulo}` : `Quedan ${Math.max(1, Math.round(left / MINUTE))} minutos: ${titulo}`
  }
  const days = Math.round((startOfDay(vence).getTime() - startOfDay(now).getTime()) / DAY)
  if (days === 0) return `Hoy cierra ${titulo}`
  if (days === 1) return `Mañana cierra ${titulo}`
  return `Faltan ${days} días: ${titulo}`
}

const pad = (n: number) => String(n).padStart(2, '0')
const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate())
const clock = (d: Date) => `${pad(d.getHours())}:${pad(d.getMinutes())}`
const dayMonth = (d: Date) => `${pad(d.getDate())}/${pad(d.getMonth() + 1)}`
/** "15/10 23:30". */
const shortDate = (d: Date) => `${dayMonth(d)} ${clock(d)}`
/** "jueves 16/10 a las 23:59". */
const longDate = (d: Date) => `${WEEKDAYS[d.getDay()]} ${dayMonth(d)} a las ${clock(d)}`

/** `aaaa-mm-ddThh:mm[:ss]` en hora local. */
function parseLocal(stamp: string): Date {
  const [day, time = '00:00'] = stamp.split('T')
  const [y, mo, d] = day!.split('-').map(Number)
  const [h, mi] = time.split(':').map(Number)
  return new Date(y!, mo! - 1, d!, h ?? 0, mi ?? 0)
}

function localStamp(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${clock(date)}`
}
