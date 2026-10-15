import type {
  NewsItem,
  PanelData,
  PendingReminder,
  ProposedChange,
  ReminderSource,
  ReminderStatus,
  UpcomingDelivery,
  WhileClosed
} from '../../shared/panel'
import type { AppDatabase } from '../db/database'
import { isTeacher } from '../miel/pages'

/** Cuántas entregas y novedades muestra el panel; el resto queda en sus pantallas. */
const MAX_UPCOMING = 6
const MAX_NEWS = 6
/** Las novedades de docentes son las de la última semana. */
const NEWS_DAYS = 7
const DAY = 24 * 60 * 60_000

export interface PanelQueryOptions {
  now?: () => Date
}

/** Lee de la base lo que muestra el panel principal. No escribe nada. */
export class PanelQuery {
  private readonly db: AppDatabase
  private readonly now: () => Date

  constructor(db: AppDatabase, options: PanelQueryOptions = {}) {
    this.db = db
    this.now = options.now ?? (() => new Date())
  }

  /**
   * `closedAt` es cuándo se cerró la app la vez anterior (ISO), o `null` si es la primera
   * vez: lo que la app vio después cuenta como novedad "mientras estuvo cerrada".
   */
  read(closedAt: string | null): PanelData {
    const now = this.now()
    return {
      proximas: this.upcoming(localStamp(now)),
      porVerificar: this.pending(localStamp(now)),
      prorrogas: this.proposals(),
      novedades: this.news(new Date(now.getTime() - NEWS_DAYS * DAY).toISOString(), closedAt),
      mientrasCerrada: closedAt ? this.whileClosed(closedAt) : null
    }
  }

  private upcoming(now: string): UpcomingDelivery[] {
    return this.db
      .all<{
        id: number
        titulo: string
        materia: string | null
        vence: string
        estado: ReminderStatus
        formato: string | null
        entrega: string | null
        comision_id: string | null
        practica_id: string | null
        fuente: string | null
      }>(
        `SELECT r.id, r.titulo, c.nombre AS materia, r.vence, r.estado, r.formato, p.entrega, r.comision_id, r.practica_id,
                (SELECT f.enlace FROM recordatorio_fuentes f WHERE f.recordatorio_id = r.id ORDER BY f.rowid LIMIT 1) AS fuente
         FROM recordatorios r
         LEFT JOIN comisiones c ON c.id = r.comision_id
         LEFT JOIN practicas p ON p.comision_id = r.comision_id AND p.id = r.practica_id
         WHERE r.estado IN ('por_verificar', 'confirmado', 'entregado') AND r.vence >= ?
         ORDER BY r.vence, r.id
         LIMIT ?`,
        [now, MAX_UPCOMING]
      )
      .map((r) => ({
        id: r.id,
        titulo: r.titulo,
        materia: r.materia,
        vence: r.vence,
        estado: r.estado,
        formato: r.formato,
        entregadaEl: r.entrega,
        enlace: r.practica_id && r.comision_id ? practiceLink(r.comision_id, r.practica_id) : r.fuente
      }))
  }

  /** Recordatorios detectados que todavía no pasaron: los vencidos ya no tiene sentido confirmarlos. */
  private pending(now: string): PendingReminder[] {
    return this.db
      .all<{ id: number; titulo: string; materia: string | null; vence: string }>(
        `SELECT r.id, r.titulo, c.nombre AS materia, r.vence
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.estado = 'por_verificar' AND r.vence >= ?
         ORDER BY r.vence, r.id`,
        [now]
      )
      .map((r) => ({ ...r, fuente: this.firstSource(r.id) }))
  }

  private proposals(): ProposedChange[] {
    return this.db
      .all<{ id: number; titulo: string; materia: string | null; vence: string; propuesta: string; frase: string | null }>(
        `SELECT r.id, r.titulo, c.nombre AS materia, r.vence, r.propuesta_vence AS propuesta, r.propuesta_frase AS frase
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.propuesta_vence IS NOT NULL AND r.estado IN ('por_verificar', 'confirmado', 'vencido')
         ORDER BY r.propuesta_vence, r.id`
      )
      .map((r) => ({ ...r }))
  }

  private firstSource(reminderId: number): ReminderSource | null {
    const f = this.db.get<{ tipo: ReminderSource['tipo']; fuente_id: string; frase: string; enlace: string }>(
      'SELECT tipo, fuente_id, frase, enlace FROM recordatorio_fuentes WHERE recordatorio_id = ? ORDER BY rowid LIMIT 1',
      [reminderId]
    )
    if (!f) return null
    const author =
      f.tipo === 'mensaje'
        ? this.db.get<{ autor: string; fecha: string }>('SELECT remitente AS autor, fecha FROM mensajes WHERE id = ?', [f.fuente_id])
        : f.tipo === 'foro'
          ? this.db.get<{ autor: string; fecha: string }>('SELECT autor, fecha FROM foro_publicaciones WHERE id = ?', [f.fuente_id])
          : f.tipo === 'correccion'
            ? this.db.get<{ autor: string | null; fecha: string }>(
                // `fuente_id` es `<comisión>/<práctica>/<fecha>`: por partes se busca con la clave primaria.
                "SELECT corrector AS autor, fecha FROM practica_historial WHERE comision_id = ? AND practica_id = ? AND tipo = 'correccion' AND fecha = ?",
                f.fuente_id.split('/')
              )
            : undefined
    return { tipo: f.tipo, frase: f.frase, enlace: f.enlace, autor: author?.autor ?? null, fecha: author?.fecha ?? null }
  }

  /** Mensajes y publicaciones de docentes, correcciones y prácticas nuevas de la última semana. */
  private news(since: string, closedAt: string | null): NewsItem[] {
    const isNew = (vistoEl: string) => closedAt !== null && vistoEl > closedAt
    const items: NewsItem[] = []

    for (const m of this.db.all<{ id: string; comision_id: string; asunto: string; remitente: string; rol: string | null; materia: string; visto_el: string }>(
      `SELECT m.id, m.comision_id, m.asunto, m.remitente, m.rol, c.nombre AS materia, m.visto_el
       FROM mensajes m JOIN comisiones c ON c.id = m.comision_id
       WHERE m.previo = 0 AND m.visto_el >= ?`,
      [since]
    )) {
      // Sin abrir no se sabe el rol: se muestra igual, porque casi todos los mensajes son de docentes.
      if (m.rol !== null && !isTeacher(m.rol)) continue
      items.push({
        key: `mensaje:${m.id}`,
        tipo: 'mensaje',
        titulo: m.asunto,
        detalle: m.rol ? `${m.remitente}, ${m.rol}` : m.remitente,
        materia: m.materia,
        vistoEl: m.visto_el,
        enlace: `/mensajeria/verEntrada/comision/${m.comision_id}/pag/1/from/entrada/id/${m.id}`,
        nuevo: isNew(m.visto_el)
      })
    }

    for (const p of this.db.all<{ id: string; tema_id: string; comision_id: string; titulo: string; autor: string; rol: string; materia: string; visto_el: string }>(
      `SELECT p.id, p.tema_id, t.comision_id, t.titulo, p.autor, p.rol, c.nombre AS materia, p.visto_el
       FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id JOIN comisiones c ON c.id = t.comision_id
       WHERE p.visto_el >= ?`,
      [since]
    )) {
      items.push({
        key: `foro:${p.id}`,
        tipo: 'foro',
        titulo: p.titulo,
        detalle: `${p.autor}, ${p.rol}`,
        materia: p.materia,
        vistoEl: p.visto_el,
        enlace: `/forov2/mensajes/comision/${p.comision_id}/tema/${p.tema_id}`,
        nuevo: isNew(p.visto_el)
      })
    }

    for (const p of this.db.all<{ id: string; comision_id: string; nombre: string; estado: string | null; nota: string | null; materia: string; previo: number; visto_el: string; cambio_el: string; correccion: string | null }>(
      `SELECT p.id, p.comision_id, p.nombre, p.estado, p.nota, c.nombre AS materia, p.previo, p.visto_el, p.cambio_el, p.correccion
       FROM practicas p JOIN comisiones c ON c.id = p.comision_id
       WHERE p.id <> '0' AND ((p.previo = 0 AND p.visto_el >= ?) OR (p.correccion IS NOT NULL AND p.cambio_el >= ? AND p.cambio_el > p.visto_el))`,
      [since, since]
    )) {
      const corrected = p.correccion !== null && p.cambio_el > p.visto_el
      const at = corrected ? p.cambio_el : p.visto_el
      items.push({
        key: `${corrected ? 'correccion' : 'practica'}:${p.comision_id}:${p.id}`,
        tipo: corrected ? 'correccion' : 'practica',
        titulo: corrected ? `Corrección de ${p.nombre}` : `Práctica nueva: ${p.nombre}`,
        detalle: corrected ? [p.estado, p.nota ? `nota ${p.nota}` : null].filter(Boolean).join(', ') : p.materia,
        materia: p.materia,
        vistoEl: at,
        enlace: practiceLink(p.comision_id, p.id),
        nuevo: isNew(at)
      })
    }

    return items.sort((a, b) => (a.vistoEl < b.vistoEl ? 1 : a.vistoEl > b.vistoEl ? -1 : 0)).slice(0, MAX_NEWS)
  }

  private whileClosed(closedAt: string): WhileClosed | null {
    const count = (sql: string) => Number(this.db.get<{ n: number }>(sql, [closedAt])?.n ?? 0)
    const result: WhileClosed = {
      desde: closedAt,
      mensajes: count('SELECT COUNT(*) AS n FROM mensajes WHERE previo = 0 AND visto_el > ?'),
      publicaciones: count('SELECT COUNT(*) AS n FROM foro_publicaciones WHERE visto_el > ?'),
      practicas: count(`SELECT COUNT(*) AS n FROM practicas WHERE id <> '0' AND previo = 0 AND visto_el > ?`),
      correcciones: count(`SELECT COUNT(*) AS n FROM practicas WHERE correccion IS NOT NULL AND cambio_el > visto_el AND cambio_el > ?`)
    }
    return result.mensajes + result.publicaciones + result.practicas + result.correcciones > 0 ? result : null
  }
}

function practiceLink(comisionId: string, practicaId: string): string {
  return `/portafolio/entregas/comision/${comisionId}/id/${practicaId}`
}

/** `aaaa-mm-ddThh:mm` en hora local, el mismo formato que los vencimientos de los recordatorios. */
function localStamp(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`
}
