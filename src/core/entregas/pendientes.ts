import type { AppDatabase } from '../db/database'
import { sameFile, type EntregaRegistrada } from './entregas-service'

/** Una entrega que salió (o está saliendo) hacia MIeL y todavía no se confirmó. */
export interface EntregaSinConfirmar {
  comisionId: string
  practicaId: string
  archivo: string
  /** Cuántas entregas mostraba la práctica antes de enviar: la nueva es una de las de más. */
  entregasAntes: number
  /** Cuándo salió (ISO). */
  enviadaEl: string
}

/** Pasado esto sin aparecer en MIeL, se deja de buscar. */
export const DIAS_DE_BUSQUEDA = 3
const DAY = 24 * 60 * 60_000

/**
 * Las entregas sin confirmar, que se siguen buscando después de cada vuelta. Las prácticas no
 * tienen contador: la vuelta siguiente lee la lista de esa comisión aunque no toque la revisión
 * completa, y si la entrega cambió, abre el detalle y guarda el historial donde se busca.
 */
export class EntregasPendientes {
  private readonly db: AppDatabase
  private readonly now: () => Date

  constructor(db: AppDatabase, now: () => Date = () => new Date()) {
    this.db = db
    this.now = now
  }

  async add(entrega: EntregaSinConfirmar): Promise<void> {
    await this.db.write((db) =>
      db.run(
        `INSERT OR REPLACE INTO entregas_sin_confirmar (comision_id, practica_id, archivo, entregas_antes, enviada_el)
         VALUES (?, ?, ?, ?, ?)`,
        [entrega.comisionId, entrega.practicaId, entrega.archivo, entrega.entregasAntes, entrega.enviadaEl]
      )
    )
  }

  /** Al confirmarla, o si al final no salió. */
  async remove(entrega: EntregaSinConfirmar): Promise<void> {
    await this.db.write((db) =>
      db.run('DELETE FROM entregas_sin_confirmar WHERE comision_id = ? AND practica_id = ? AND enviada_el = ?', [
        entrega.comisionId, entrega.practicaId, entrega.enviadaEl
      ])
    )
  }

  /**
   * Comisiones cuya lista de prácticas no se leyó desde que salió una de sus entregas sin
   * confirmar. Se lee una sola vez de más: después las sigue la revisión completa.
   */
  comisiones(): string[] {
    return this.db
      .all<{ comision_id: string }>(
        `SELECT DISTINCT e.comision_id FROM entregas_sin_confirmar e JOIN comisiones c ON c.id = e.comision_id
         WHERE c.practicas_leidas_el IS NULL OR c.practicas_leidas_el < e.enviada_el`
      )
      .map((row) => row.comision_id)
  }

  /**
   * Después de cada vuelta: busca cada una en el historial guardado de su práctica. Las que
   * aparecen dejan de buscarse y se devuelven, para avisar "Entrega registrada". Las que pasaron
   * los días de búsqueda sin aparecer se descartan.
   */
  check(): Promise<EntregaRegistrada[]> {
    return this.db.write((db) => {
      const pending = db.all<{ comision_id: string; practica_id: string; archivo: string; entregas_antes: number; enviada_el: string }>(
        'SELECT comision_id, practica_id, archivo, entregas_antes, enviada_el FROM entregas_sin_confirmar ORDER BY enviada_el'
      )
      const limit = new Date(this.now().getTime() - DIAS_DE_BUSQUEDA * DAY).toISOString()
      const found: EntregaRegistrada[] = []
      for (const p of pending) {
        // El historial va de la más nueva a la más vieja.
        const entregas = db.all<{ fecha: string; numero: number | null; archivo: string | null; visto_el: string }>(
          `SELECT fecha, numero, archivo, visto_el FROM practica_historial
           WHERE comision_id = ? AND practica_id = ? AND tipo = 'entrega' ORDER BY fecha DESC`,
          [p.comision_id, p.practica_id]
        )
        // Es una de las de más, guardada después de enviar: así no cuenta una vieja del mismo archivo.
        // En una grupal, una de más puede ser de un compañero: tiene que ser el mismo archivo.
        const nueva = entregas
          .slice(0, Math.max(0, entregas.length - p.entregas_antes))
          .find((e) => e.visto_el >= p.enviada_el && (e.archivo === null || sameFile(e.archivo, p.archivo)))
        if (nueva) found.push({ comisionId: p.comision_id, practicaId: p.practica_id, fecha: nueva.fecha, numero: nueva.numero })
        if (nueva || p.enviada_el < limit) {
          db.run('DELETE FROM entregas_sin_confirmar WHERE comision_id = ? AND practica_id = ? AND enviada_el = ?', [
            p.comision_id, p.practica_id, p.enviada_el
          ])
        }
      }
      return found
    })
  }
}
