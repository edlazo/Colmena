import type { PanelData } from '../../shared/panel'
import { SettingKey, type AppDatabase } from '../db/database'
import type { ReminderStore } from '../db/reminders'
import { PanelQuery } from './panel-query'

type Listener = () => void

/**
 * El panel principal: lo que muestra y lo que se puede hacer desde ahí con los
 * recordatorios. Avisa cada vez que cambian los datos, para que la interfaz los vuelva a pedir.
 */
export class PanelService {
  private readonly db: AppDatabase
  private readonly reminders: ReminderStore
  private readonly query: PanelQuery
  private readonly listeners = new Set<Listener>()

  constructor(db: AppDatabase, reminders: ReminderStore, query: PanelQuery = new PanelQuery(db)) {
    this.db = db
    this.reminders = reminders
    this.query = query
  }

  get(): PanelData {
    // Se lee cada vez: cambia cada vez que se esconde la ventana, con la app abierta.
    return this.query.read(this.db.setting(SettingKey.closedAt))
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Se llama cuando cambian los datos por afuera del panel, por ejemplo al terminar una vuelta. */
  changed(): void {
    for (const listener of this.listeners) listener()
  }

  confirm(id: number): Promise<PanelData> {
    return this.act(() => this.reminders.confirm(id))
  }

  discard(id: number): Promise<PanelData> {
    return this.act(() => this.reminders.discard(id))
  }

  acceptChange(id: number): Promise<PanelData> {
    return this.act(() => this.reminders.acceptProposal(id))
  }

  rejectChange(id: number): Promise<PanelData> {
    return this.act(() => this.reminders.rejectProposal(id))
  }

  /**
   * Anota cuándo se escondió la ventana o se salió de la app: lo que llegue después es lo de
   * "mientras no estabas". Minimizar no cuenta.
   */
  async recordClose(at: Date = new Date()): Promise<void> {
    await this.db.write((db) => {
      db.run('INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)', [SettingKey.closedAt, at.toISOString()])
    })
    this.changed()
  }

  private async act(change: () => Promise<void>): Promise<PanelData> {
    await change()
    this.changed()
    return this.get()
  }
}
