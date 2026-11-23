import { randomBytes } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeAll, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { ReminderStore } from '../src/core/db/reminders'
import { MateriasService } from '../src/core/materias/materias-service'
import { NotificationStore } from '../src/core/notifications/store'
import { PanelQuery } from '../src/core/panel/panel-query'
import { PanelService } from '../src/core/panel/panel-service'
import { RemindersService } from '../src/core/reminders/reminders-service'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

// Lo que devuelve la app de Electron por IPC con la base de `fixtures/espejo/datos.sql`. Los tests de
// Colmena (Rust) leen la misma base en modo espejo y comparan con estos archivos. Si cambia una
// consulta, este test falla: `npx vitest run -u` los actualiza, y los tests de Rust muestran qué hay
// que cambiar del otro lado.
const NOW = new Date('2026-10-14T15:00:00.000Z')
const now = () => NOW

let lecturas: Record<string, unknown>

beforeAll(async () => {
  const db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES), now })
  const datos = readFileSync(join(process.cwd(), 'fixtures', 'espejo', 'datos.sql'), 'utf8')
  await db.write((tx) => {
    for (const sentencia of datos.split(/;\s*\n/).filter((s) => s.trim())) tx.run(sentencia)
  })
  const store = new ReminderStore(db, now)
  const panel = new PanelService(db, store, new PanelQuery(db, { now }))
  const materias = new MateriasService(db, now)
  const notificaciones = new NotificationStore(db, now)
  lecturas = {
    panel: { panel: panel.get() },
    materias: { lista: materias.list(), '1001': materias.get('1001'), '1002': materias.get('1002'), '9999': materias.get('9999') },
    recordatorios: { recordatorios: new RemindersService(db, store, panel).list() },
    notificaciones: { lista: notificaciones.list(), sinLeer: notificaciones.unreadCount() }
  }
})

it.each(['panel', 'materias', 'recordatorios', 'notificaciones'])('lo que devuelve la app de Electron de %s', async (nombre) => {
  await expect(`${JSON.stringify(lecturas[nombre], null, 2)}\n`).toMatchFileSnapshot(`../fixtures/espejo/consultas/${nombre}.json`)
})
