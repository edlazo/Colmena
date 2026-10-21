import { randomBytes } from 'node:crypto'
import initSqlJs from 'sql.js'
import { describe, expect, it } from 'vitest'
import { DatabaseAccountData } from '../src/core/db/account-data'
import { KEY_BYTES, seal, UnreadableDataError } from '../src/core/db/cipher'
import { AppDatabase, SettingKey, type BlobStorage } from '../src/core/db/database'
import { MIGRATIONS } from '../src/core/db/migrations'
import { DatabaseSyncHistory } from '../src/core/db/sync-history'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  writes = 0

  async read(): Promise<Uint8Array | null> {
    return this.data
  }

  async write(data: Uint8Array): Promise<void> {
    this.data = data
    this.writes++
  }
}

const INSTALL = new Date('2026-10-13T12:00:00.000Z')

function setup() {
  const storage = new MemoryStorage()
  const key = randomBytes(KEY_BYTES)
  const open = (now: Date = INSTALL) => AppDatabase.open({ storage, key, now: () => now })
  return { storage, key, open }
}

describe('abrir', () => {
  it('crea una base nueva con el esquema y la fecha de instalación', async () => {
    const { storage, open } = setup()

    const db = await open()

    expect(db.setting(SettingKey.installedAt)).toBe('2026-10-13T12:00:00.000Z')
    expect(db.get('PRAGMA user_version')).toEqual({ user_version: MIGRATIONS.length })
    expect(storage.writes).toBe(1)
  })

  it('lo que queda guardado está encriptado', async () => {
    const { storage, open } = setup()
    const db = await open()
    await db.write((tx) => tx.run(`INSERT INTO ajustes VALUES ('nota', 'entregar el viernes')`))

    const saved = Buffer.from(storage.data!)

    expect(saved.subarray(0, 4).toString()).toBe('NUDB')
    for (const plain of ['SQLite format 3', 'ajustes', 'entregar el viernes', 'instalada_el']) {
      expect(saved.includes(plain)).toBe(false)
    }
  })

  it('al reabrir recupera los datos y conserva la fecha de instalación', async () => {
    const { storage, open } = setup()
    const first = await open()
    await first.write((tx) => tx.run(`INSERT INTO ajustes VALUES ('nota', 'entregar el viernes')`))
    await first.close()
    const writes = storage.writes

    const second = await open(new Date('2027-01-01T00:00:00.000Z'))

    expect(second.setting('nota')).toBe('entregar el viernes')
    expect(second.setting(SettingKey.installedAt)).toBe('2026-10-13T12:00:00.000Z')
    expect(storage.writes).toBe(writes)
  })

  it('no abre con otra clave', async () => {
    const { storage, open } = setup()
    await open()

    await expect(AppDatabase.open({ storage, key: randomBytes(KEY_BYTES) })).rejects.toBeInstanceOf(
      UnreadableDataError
    )
  })

  it('lleva al esquema actual una base de una versión anterior', async () => {
    const { storage, key, open } = setup()
    const SQL = await initSqlJs()
    storage.data = seal(key, new SQL.Database().export())

    const db = await open()

    expect(db.get('PRAGMA user_version')).toEqual({ user_version: MIGRATIONS.length })
    expect(db.setting(SettingKey.installedAt)).toBe('2026-10-13T12:00:00.000Z')
  })

  it('no toca una base creada por una versión más nueva de la app', async () => {
    const { storage, key, open } = setup()
    const SQL = await initSqlJs()
    const newer = new SQL.Database()
    newer.exec(`PRAGMA user_version = ${MIGRATIONS.length + 1}`)
    storage.data = seal(key, newer.export())
    const before = storage.data

    await expect(open()).rejects.toThrow('versión más nueva')
    expect(storage.data).toBe(before)
  })
})

describe('write', () => {
  it('guarda en disco antes de terminar', async () => {
    const { storage, open } = setup()
    const db = await open()
    const writes = storage.writes

    const result = await db.write((tx) => {
      tx.run('INSERT INTO ajustes VALUES (?, ?)', ['a', '1'])
      tx.run('INSERT INTO ajustes VALUES (?, ?)', ['b', '2'])
      return tx.all('SELECT clave FROM ajustes WHERE clave IN (?, ?) ORDER BY clave', ['a', 'b'])
    })

    expect(result).toEqual([{ clave: 'a' }, { clave: 'b' }])
    expect(storage.writes).toBe(writes + 1)
  })

  it('si falla no queda ningún cambio, ni en memoria ni en disco', async () => {
    const { storage, open } = setup()
    const db = await open()
    const writes = storage.writes

    await expect(
      db.write((tx) => {
        tx.run('INSERT INTO ajustes VALUES (?, ?)', ['a', '1'])
        throw new Error('algo salió mal')
      })
    ).rejects.toThrow('algo salió mal')

    expect(db.setting('a')).toBeNull()
    expect(storage.writes).toBe(writes)
  })

  it('sigue funcionando después de un fallo', async () => {
    const { open } = setup()
    const db = await open()
    await db.write(() => {
      throw new Error('algo salió mal')
    }).catch(() => undefined)

    await db.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['a', '1']))

    expect(db.setting('a')).toBe('1')
  })

  it('mantiene las claves foráneas activas después de guardar', async () => {
    const { open } = setup()
    const db = await open()

    await db.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['a', '1']))

    expect(db.get('PRAGMA foreign_keys')).toEqual({ foreign_keys: 1 })
  })
})

describe('wipe', () => {
  it('deja una base vacía con una fecha de instalación nueva, también en disco', async () => {
    const { storage, key } = setup()
    let now = INSTALL
    const db = await AppDatabase.open({ storage, key, now: () => now })
    await db.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['nota', 'vieja']))

    now = new Date('2026-11-01T08:00:00.000Z')
    await db.wipe()

    expect(db.setting('nota')).toBeNull()
    expect(db.setting(SettingKey.installedAt)).toBe('2026-11-01T08:00:00.000Z')
    const reopened = await AppDatabase.open({ storage, key })
    expect(reopened.setting('nota')).toBeNull()
  })
})

describe('datos de la cuenta', () => {
  async function account() {
    const { open } = setup()
    const db = await open()
    return { db, data: new DatabaseAccountData(db) }
  }

  it('una base sin dueño se vacía antes de quedar a nombre de la primera cuenta', async () => {
    const { db, data } = await account()
    await db.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['nota', 'sin dueño']))

    await data.claim('alumno')

    expect(db.setting(SettingKey.owner)).toBe('alumno')
    expect(db.setting('nota')).toBeNull()
  })

  it('antes de borrar la base (otra cuenta, o cerrar sesión) se borra lo de afuera, como el calendario de Google', async () => {
    const { open } = setup()
    const db = await open()
    const seen: (string | null)[] = []
    const data = new DatabaseAccountData(db, async () => void seen.push(db.setting(SettingKey.owner)))
    await data.claim('alumno')
    await data.claim('alumno')
    await data.claim('otra')
    await data.wipe()

    // Se avisa con la base todavía entera: la primera vez no tenía dueño; la misma cuenta no borra nada.
    expect(seen).toEqual([null, 'alumno', 'otra'])
  })

  it('la misma cuenta conserva sus datos, sin importar mayúsculas', async () => {
    const { db, data } = await account()
    await data.claim('alumno')
    await db.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['nota', 'mía']))

    await data.claim('ALUMNO ')

    expect(db.setting('nota')).toBe('mía')
  })

  it('otra cuenta empieza con la base vacía', async () => {
    const { db, data } = await account()
    await data.claim('alumno')
    await db.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['nota', 'mía']))

    await data.claim('otra')

    expect(db.setting(SettingKey.owner)).toBe('otra')
    expect(db.setting('nota')).toBeNull()
  })

  it('wipe borra también de quién eran', async () => {
    const { db, data } = await account()
    await data.claim('alumno')

    await data.wipe()

    expect(db.setting(SettingKey.owner)).toBeNull()
  })
})

describe('historial de sincronización', () => {
  it('sin vueltas anotadas no devuelve nada', async () => {
    const { open } = setup()

    expect(new DatabaseSyncHistory(await open()).lastRoundAt()).toBeNull()
  })

  it('recuerda la última vuelta después de reabrir la base', async () => {
    const { open } = setup()
    const first = await open()
    await new DatabaseSyncHistory(first).recordRound(new Date('2026-10-14T13:20:00.000Z'))
    await new DatabaseSyncHistory(first).recordRound(new Date('2026-10-14T13:41:00.000Z'))
    await first.close()

    const history = new DatabaseSyncHistory(await open())

    expect(history.lastRoundAt()).toEqual(new Date('2026-10-14T13:41:00.000Z'))
  })
})
