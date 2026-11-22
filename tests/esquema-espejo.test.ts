import { randomBytes } from 'node:crypto'
import { expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

// Los tests de Colmena (Rust) arman sus bases con este esquema, el que dejan las migraciones de
// la app de Electron. Si cambia una migración, este test falla: `npx vitest run -u` lo actualiza.
it('el esquema que usa el modo espejo es el de las migraciones', async () => {
  const db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  const statements = db
    .all<{ sql: string }>("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY rowid")
    .map((row) => `${row.sql};`)
  await expect(`${statements.join('\n\n')}\n`).toMatchFileSnapshot('../fixtures/espejo/esquema.sql')
})
