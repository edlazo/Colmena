import type { DatosDeRecordatorio, Recordatorio } from '../../shared/reminders'
import type { AppDatabase } from '../db/database'
import type { ReminderStore } from '../db/reminders'
import { PanelQuery } from '../panel/panel-query'
import type { PanelService } from '../panel/panel-service'

type Row = Omit<Recordatorio, 'grupal' | 'propuesta' | 'fuente'> & {
  grupal: number | null
  propuesta_vence: string | null
  propuesta_frase: string | null
}

/**
 * La pantalla de recordatorios: todos, en cualquier estado, y lo que se puede hacer con cada uno.
 * Cada cambio avisa al panel, que es quien le dice a la interfaz que vuelva a pedir los datos.
 */
export class RemindersService {
  private readonly db: AppDatabase
  private readonly store: ReminderStore
  private readonly panel: PanelService
  private readonly query: PanelQuery

  constructor(db: AppDatabase, store: ReminderStore, panel: PanelService) {
    this.db = db
    this.store = store
    this.panel = panel
    this.query = new PanelQuery(db)
  }

  /** Por estado (primero lo que pide atención) y, dentro de cada uno, por fecha. */
  list(): Recordatorio[] {
    return this.db
      .all<Row>(
        `SELECT r.id, r.titulo, r.comision_id AS comisionId, c.nombre AS materia, r.vence, r.estado, r.origen, r.formato, r.notas,
                r.propuesta_vence, r.propuesta_frase, p.nombre AS practica, p.id AS practicaId, p.entrega AS entregadaEl,
                (p.nombre LIKE '%grupal%' OR EXISTS (SELECT 1 FROM practica_historial h
                   WHERE h.comision_id = p.comision_id AND h.practica_id = p.id AND h.grupo IS NOT NULL)) AS grupal
         FROM recordatorios r
         LEFT JOIN comisiones c ON c.id = r.comision_id
         LEFT JOIN practicas p ON p.comision_id = r.comision_id AND p.id = r.practica_id
         ORDER BY CASE r.estado WHEN 'por_verificar' THEN 0 WHEN 'confirmado' THEN 1 WHEN 'vencido' THEN 2 WHEN 'entregado' THEN 3 ELSE 4 END,
                  r.vence, r.id`
      )
      .map(({ propuesta_vence, propuesta_frase, grupal, ...r }) => ({
        ...r,
        grupal: grupal === 1,
        propuesta: propuesta_vence ? { vence: propuesta_vence, frase: propuesta_frase } : null,
        fuente: this.query.source(r.id)
      }))
  }

  /** "Lo entregó otro compañero". */
  markDelivered(id: number): Promise<void> {
    return this.act(() => this.store.markDelivered(id))
  }

  /** "Volver a activar" uno descartado o dado por entregado por error. */
  restore(id: number): Promise<void> {
    return this.act(() => this.store.restore(id))
  }

  edit(id: number, datos: DatosDeRecordatorio): Promise<void> {
    const { titulo, vence, formato, notas } = datos
    return this.act(() => this.store.edit(id, { titulo, vence, formato, notas }))
  }

  create(datos: DatosDeRecordatorio): Promise<void> {
    return this.act(async () => void (await this.store.createManual(datos)))
  }

  private async act(change: () => Promise<void>): Promise<void> {
    await change()
    this.panel.changed()
  }
}
