import type { RequestLog, RequestLogEntry } from '../brake/braked-session'
import type { AppDatabase } from './database'

/** Cuánto se conserva el registro de peticiones. */
const KEEP_DAYS = 30

export class DatabaseRequestLog implements RequestLog {
  private readonly db: AppDatabase

  constructor(db: AppDatabase) {
    this.db = db
  }

  async add(entry: RequestLogEntry): Promise<void> {
    const oldest = new Date(entry.hora.getTime() - KEEP_DAYS * 24 * 60 * 60_000)
    await this.db.write((db) => {
      db.run('INSERT INTO peticiones (hora, metodo, pagina, resultado, estado) VALUES (?, ?, ?, ?, ?)', [
        entry.hora.toISOString(),
        entry.metodo,
        entry.pagina,
        entry.resultado,
        entry.estado
      ])
      db.run('DELETE FROM peticiones WHERE hora < ?', [oldest.toISOString()])
    })
  }
}
