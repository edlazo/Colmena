import type { AppNotification, NotificationKind } from '../../shared/notifications'
import type { AppDatabase } from '../db/database'

/** Una notificación antes de guardarla. */
export interface NotificationDraft {
  /** Identifica de qué es: la misma clave nunca se avisa dos veces. */
  clave: string
  tipo: NotificationKind
  titulo: string
  cuerpo: string
  enlace: string | null
  /** Materia, para agrupar varios avisos en uno. No se guarda. */
  materia?: string | null
}

/** El historial se guarda 30 días, como el registro de actividad. */
const KEEP_DAYS = 30
const DAY = 24 * 60 * 60_000

/** Una notificación recién guardada, con la materia para poder agruparla. */
export type AddedNotification = AppNotification & { materia: string | null }

type Row = { id: number; tipo: NotificationKind; titulo: string; cuerpo: string; enlace: string | null; creada_el: string; leida_el: string | null }

/** Historial de notificaciones en la base de datos. */
export class NotificationStore {
  private readonly db: AppDatabase
  private readonly now: () => Date

  constructor(db: AppDatabase, now: () => Date = () => new Date()) {
    this.db = db
    this.now = now
  }

  /** Guarda las que no se habían avisado y devuelve solo esas, en el mismo orden. */
  add(drafts: NotificationDraft[]): Promise<AddedNotification[]> {
    if (drafts.length === 0) return Promise.resolve([])
    const at = this.now().toISOString()
    return this.db.write((db) => {
      const added: AddedNotification[] = []
      for (const d of drafts) {
        if (db.get('SELECT 1 FROM notificaciones WHERE clave = ?', [d.clave])) continue
        db.run('INSERT INTO notificaciones (clave, tipo, titulo, cuerpo, enlace, creada_el) VALUES (?, ?, ?, ?, ?, ?)', [
          d.clave,
          d.tipo,
          d.titulo,
          d.cuerpo,
          d.enlace,
          at
        ])
        const id = Number(db.get<{ id: number }>('SELECT last_insert_rowid() AS id')?.id)
        added.push({ id, tipo: d.tipo, titulo: d.titulo, cuerpo: d.cuerpo, enlace: d.enlace, creadaEl: at, leida: false, materia: d.materia ?? null })
      }
      db.run('DELETE FROM notificaciones WHERE creada_el < ?', [new Date(this.now().getTime() - KEEP_DAYS * DAY).toISOString()])
      return added
    })
  }

  /** ¿Ya se avisó esta clave? */
  has(clave: string): boolean {
    return Boolean(this.db.get('SELECT 1 FROM notificaciones WHERE clave = ?', [clave]))
  }

  /** Las más recientes primero. */
  list(limit = 100): AppNotification[] {
    return this.db
      .all<Row>('SELECT id, tipo, titulo, cuerpo, enlace, creada_el, leida_el FROM notificaciones ORDER BY creada_el DESC, id DESC LIMIT ?', [limit])
      .map((r) => ({ id: r.id, tipo: r.tipo, titulo: r.titulo, cuerpo: r.cuerpo, enlace: r.enlace, creadaEl: r.creada_el, leida: r.leida_el !== null }))
  }

  unreadCount(): number {
    return Number(this.db.get<{ n: number }>('SELECT COUNT(*) AS n FROM notificaciones WHERE leida_el IS NULL')?.n ?? 0)
  }

  markAllRead(): Promise<void> {
    const at = this.now().toISOString()
    return this.db.write((db) => db.run('UPDATE notificaciones SET leida_el = ? WHERE leida_el IS NULL', [at]))
  }
}
