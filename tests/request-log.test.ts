import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import type { RequestLogEntry } from '../src/core/brake/braked-session'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { DatabaseRequestLog } from '../src/core/db/request-log'

class CountingStorage implements BlobStorage {
  data: Uint8Array | null = null
  writes = 0
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => {
    this.writes++
    this.data = data
  }
}

const entry = (pagina: string, hora = new Date()): RequestLogEntry => ({
  hora,
  metodo: 'GET',
  pagina,
  resultado: 'ok',
  estado: 200
})

let storage: CountingStorage
let db: AppDatabase
let log: DatabaseRequestLog

const rows = () => db.all<{ pagina: string }>('SELECT pagina FROM peticiones ORDER BY id').map((r) => r.pagina)

beforeEach(async () => {
  storage = new CountingStorage()
  db = await AppDatabase.open({ storage, key: randomBytes(KEY_BYTES) })
  log = new DatabaseRequestLog(db)
})

describe('registro de peticiones', () => {
  it('fuera de una vuelta guarda cada petición enseguida', async () => {
    await log.add(entry('/'))

    expect(rows()).toEqual(['/'])
  })

  it('durante una vuelta junta las peticiones y las guarda de una sola vez', async () => {
    const before = storage.writes
    log.hold()
    for (let i = 0; i < 40; i++) await log.add(entry(`/pagina/${i}`))
    expect(rows()).toEqual([])
    expect(storage.writes).toBe(before)

    await log.flush()

    expect(rows()).toHaveLength(40)
    expect(storage.writes).toBe(before + 1)
  })

  it('borra las filas de más de 30 días, una vez por día', async () => {
    const old = new Date(Date.now() - 31 * 24 * 60 * 60_000)
    await db.write((tx) =>
      tx.run(`INSERT INTO peticiones (hora, metodo, pagina, resultado, estado) VALUES (?, 'GET', '/vieja', 'ok', 200)`, [
        old.toISOString()
      ])
    )

    await log.add(entry('/hoy'))
    expect(rows()).toEqual(['/hoy'])

    await db.write((tx) =>
      tx.run(`INSERT INTO peticiones (hora, metodo, pagina, resultado, estado) VALUES (?, 'GET', '/vieja', 'ok', 200)`, [
        old.toISOString()
      ])
    )
    await log.add(entry('/otra'))
    expect(rows()).toEqual(['/hoy', '/vieja', '/otra'])
  })
})
