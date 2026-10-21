import type { AccountData } from '../auth/account-data'
import { SettingKey, type AppDatabase } from './database'

export class DatabaseAccountData implements AccountData {
  private readonly db: AppDatabase
  /** Antes de borrar la base: lo que la cuenta dejó fuera de la PC (el calendario de Google) se borra primero. */
  private readonly beforeWipe: () => Promise<void>

  constructor(db: AppDatabase, beforeWipe: () => Promise<void> = async () => {}) {
    this.db = db
    this.beforeWipe = beforeWipe
  }

  async claim(usuario: string): Promise<void> {
    const owner = this.db.setting(SettingKey.owner)
    if (owner !== null && sameUser(owner, usuario)) return

    // Los mensajes y foros de una cuenta no tienen que quedar a la vista de otra. Datos sin
    // dueño también se borran: solo pueden ser restos de una cuenta que ya cerró sesión.
    await this.beforeWipe()
    await this.db.wipe()
    await this.db.write((db) => {
      db.run('INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)', [SettingKey.owner, usuario])
    })
  }

  async wipe(): Promise<void> {
    await this.beforeWipe()
    await this.db.wipe()
  }

  nombre(): string | null {
    return this.db.setting(SettingKey.nombre)
  }
}

function sameUser(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}
