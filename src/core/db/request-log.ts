import type { RequestLog, RequestLogEntry } from '../brake/braked-session'
import type { AppDatabase } from './database'

/** Cuánto se conserva el registro de peticiones. */
const KEEP_DAYS = 30

/**
 * Registro de peticiones en la base. Cada guardado reescribe la base entera, así que
 * durante una vuelta las entradas se juntan en memoria y se guardan todas al terminarla.
 * Fuera de una vuelta (inicio de sesión, captura) se guardan enseguida.
 */
export class DatabaseRequestLog implements RequestLog {
  private readonly db: AppDatabase
  private pending: RequestLogEntry[] = []
  private holding = false
  /** Día de la última limpieza de filas viejas: se hace una vez por día. */
  private purgedOn: string | null = null

  constructor(db: AppDatabase) {
    this.db = db
  }

  async add(entry: RequestLogEntry): Promise<void> {
    this.pending.push(entry)
    if (!this.holding) await this.flush()
  }

  /** Empieza a juntar las entradas en memoria hasta `flush`. */
  hold(): void {
    this.holding = true
  }

  /** Guarda en la base todo lo que estaba pendiente. */
  async flush(): Promise<void> {
    this.holding = false
    if (this.pending.length === 0) return
    const entries = this.pending
    this.pending = []

    const today = entries[entries.length - 1]!.hora.toDateString()
    const purge = this.purgedOn !== today
    await this.db.write((db) => {
      for (const e of entries) {
        db.run('INSERT INTO peticiones (hora, metodo, pagina, resultado, estado) VALUES (?, ?, ?, ?, ?)', [
          e.hora.toISOString(),
          e.metodo,
          e.pagina,
          e.resultado,
          e.estado
        ])
      }
      if (purge) {
        const oldest = new Date(Date.now() - KEEP_DAYS * 24 * 60 * 60_000)
        db.run('DELETE FROM peticiones WHERE hora < ?', [oldest.toISOString()])
      }
    })
    if (purge) this.purgedOn = today
  }
}
