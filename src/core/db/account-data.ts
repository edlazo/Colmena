import type { AccountData } from '../auth/account-data'
import { SettingKey, type AppDatabase } from './database'

export class DatabaseAccountData implements AccountData {
  private readonly db: AppDatabase

  constructor(db: AppDatabase) {
    this.db = db
  }

  async claim(usuario: string): Promise<void> {
    const owner = this.db.setting(SettingKey.owner)
    if (owner !== null && sameUser(owner, usuario)) return

    // Los mensajes y foros de una cuenta no tienen que quedar a la vista de otra. Datos sin
    // dueño también se borran: solo pueden ser restos de una cuenta que ya cerró sesión.
    await this.db.wipe()
    await this.db.write((db) => {
      db.run('INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)', [SettingKey.owner, usuario])
    })
  }

  wipe(): Promise<void> {
    return this.db.wipe()
  }

  nombre(): string | null {
    return this.db.setting(SettingKey.nombre)
  }
}

function sameUser(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}
