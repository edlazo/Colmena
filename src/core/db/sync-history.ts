import type { SyncHistory } from '../sync/sync-loop'
import { SettingKey, type AppDatabase } from './database'

export class DatabaseSyncHistory implements SyncHistory {
  private readonly db: AppDatabase

  constructor(db: AppDatabase) {
    this.db = db
  }

  lastRoundAt(): Date | null {
    const saved = this.db.setting(SettingKey.lastRoundAt)
    if (saved === null) return null
    const date = new Date(saved)
    return Number.isNaN(date.getTime()) ? null : date
  }

  async recordRound(at: Date): Promise<void> {
    await this.db.write((db) => {
      db.run('INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)', [SettingKey.lastRoundAt, at.toISOString()])
    })
  }
}
