import { randomBytes } from 'node:crypto'
import { describe, expect, it } from 'vitest'
import { DatabaseAccountData } from '../src/core/db/account-data'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { MielStore } from '../src/core/db/miel-store'
import type { Comision, Evento, PaginaPrincipal } from '../src/core/miel/pages'
import { SyncRound, type MielPages } from '../src/core/sync/round'
import { SyncSchedule } from '../src/core/sync/schedule'
import { SyncLoop, type SyncHistory } from '../src/core/sync/sync-loop'

/**
 * Cerrar sesión mientras hay una vuelta en curso no tiene que dejar datos de esa cuenta
 * en la base de la siguiente. Caso informado en la revisión del PR #14.
 */

class Mem implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

const materiaDeA: Comision = {
  id: '555',
  nombre: 'Materia de A',
  codigo: '3621',
  comision: '01-1300',
  rol: 'Alumno/a',
  sinLeer: { mensajes: 0, foro: 0 }
}

const openDb = () => AppDatabase.open({ storage: new Mem(), key: randomBytes(KEY_BYTES) })

describe('cerrar sesión con una vuelta en curso', () => {
  // El test de la revisión, tal cual: la respuesta llega después de cortar y borrar.
  it('una respuesta que llega después de cerrar sesión no queda en la base de la otra cuenta', async () => {
    const db = await openDb()
    const account = new DatabaseAccountData(db)
    await account.claim('cuenta.a')
    let release!: (page: PaginaPrincipal) => void
    const pages = { mainPage: () => new Promise<PaginaPrincipal>((r) => (release = r)) } as unknown as MielPages
    const round = new SyncRound({ pages, store: new MielStore(db), ensureSession: async () => true, wait: async () => {} })

    const abort = new AbortController()
    const running = round.run(abort.signal).catch((e: unknown) => e)
    abort.abort() // sync.stop()
    await account.wipe() // auth.signOut()
    release({ comisiones: [materiaDeA], nombre: 'CUENTA, A' })
    await running
    await account.claim('cuenta.b')

    expect(db.all('SELECT id FROM comisiones')).toEqual([])
  })

  it('cerrar sesión espera a que la vuelta corte su pedido antes de borrar la base, también con eventos personales', async () => {
    const db = await openDb()
    const account = new DatabaseAccountData(db)
    await account.claim('cuenta.a')
    let asked = () => {}
    const requested = new Promise<void>((resolve) => (asked = resolve))

    // MIeL que nunca responde: solo termina si el pedido se cancela, como el de verdad.
    const hanging = <T>(signal?: AbortSignal) =>
      new Promise<T>((_resolve, reject) => {
        asked()
        signal?.addEventListener('abort', () => reject(signal.reason), { once: true })
      })
    const evento: Evento = { fecha: '2026-10-30', comisionId: null, curso: 'Calendario personal', nombre: 'Estudiar', lugar: '', horario: '' }
    // La página principal llega; el calendario, con un evento personal, queda en camino.
    const pages: MielPages = {
      mainPage: async () => ({ comisiones: [materiaDeA], nombre: null }),
      inbox: async () => ({ mensajes: [], paginas: 1 }),
      forumTopics: async () => [],
      practicas: async () => [],
      practica: async () => [],
      calendar: (signal) => hanging<Evento[]>(signal).then(() => [evento]),
      material: async () => [],
      message: async () => {
        throw new Error('no se usa en este test')
      },
      topic: async () => []
    }
    const history: SyncHistory = { lastRoundAt: () => null, recordRound: async () => {} }
    const round = new SyncRound({ pages, store: new MielStore(db), ensureSession: async () => true, wait: async () => {} })
    const loop = new SyncLoop({ schedule: new SyncSchedule(), history, round: (signal) => round.run(signal).then(() => {}) })

    loop.start()
    const manual = loop.syncNow()
    await requested
    expect(db.all('SELECT id FROM comisiones')).toEqual([{ id: '555' }])

    // Lo que hace el botón "Cerrar sesión".
    await loop.stop()
    await account.wipe()
    await manual
    await account.claim('cuenta.b')

    expect(db.all('SELECT id FROM comisiones')).toEqual([])
    expect(db.all('SELECT id FROM eventos')).toEqual([])
  })
})
