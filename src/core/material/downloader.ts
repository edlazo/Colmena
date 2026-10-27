import type { AppDatabase } from '../db/database'
import { NotLoggedInError, readAgainIfExpired } from '../miel/pages'
import { MielError } from '../miel/session'

/** Los archivos del material en la PC: una carpeta por comisión. Lo cumple `DiskMaterialFiles`. */
export interface MaterialFiles {
  /** Guarda el archivo entero: hasta que termina de escribirse, no aparece con su nombre. */
  write(comisionId: string, name: string, bytes: Uint8Array): Promise<void>
  /** Los archivos guardados, por comisión. Incluye los que quedaron a medio escribir, para que `cleanup` los borre. */
  list(): Promise<Map<string, string[]>>
  /** Borra un archivo, o sin `name` la carpeta entera de la comisión. */
  remove(comisionId: string, name?: string): Promise<void>
  /** Dónde está un archivo en la PC, o sin `name` la carpeta de la comisión. */
  path(comisionId: string, name?: string): string
}

/** Lo cumple `MielClient`. */
export interface MaterialClient {
  download(path: string, signal?: AbortSignal, mode?: { firstDownload?: boolean; manual?: boolean }): Promise<Uint8Array>
}

/** Un archivo para bajar, con la versión que muestra MIeL ("subida|bytes"). */
export interface PendingFile {
  comisionId: string
  id: string
  url: string
  archivo: string | null
  version: string
  /** Parte de la primera bajada de su materia: el freno la cuenta aparte. */
  first: boolean
}

/** Un archivo que falla se deja de pedir solo después de esto; "Bajar ahora" lo intenta igual. */
export const MAX_DOWNLOAD_ATTEMPTS = 3

const VERSION = "m.subida || '|' || COALESCE(m.bytes, '')"

export interface MaterialDownloaderOptions {
  db: AppDatabase
  client: MaterialClient
  files: MaterialFiles
  /** Intenta recuperar la sesión de MIeL. Devuelve si quedó iniciada. */
  ensureSession: () => Promise<boolean>
  now?: () => Date
}

/**
 * Baja los archivos del material de las materias que se siguen. La primera bajada de cada materia
 * intenta una vez cada archivo; después se bajan los nuevos, los que cambiaron de fecha o de tamaño
 * y los que fallaron, hasta `MAX_DOWNLOAD_ATTEMPTS` veces.
 */
export class MaterialDownloader {
  private readonly db: AppDatabase
  private readonly client: MaterialClient
  private readonly files: MaterialFiles
  private readonly ensureSession: () => Promise<boolean>
  private readonly now: () => Date

  constructor(options: MaterialDownloaderOptions) {
    this.db = options.db
    this.client = options.client
    this.files = options.files
    this.ensureSession = options.ensureSession
    this.now = options.now ?? (() => new Date())
  }

  /**
   * Lo que falta bajar, en el orden de las materias y de MIeL. Con `first`, solo lo de las materias
   * cuya primera bajada no terminó y que todavía no se intentó; sin `first`, lo de las demás.
   */
  pending(first: boolean, limit: number): PendingFile[] {
    if (limit <= 0) return []
    return this.db
      .all<{ comision_id: string; id: string; url: string; archivo: string | null; version: string }>(
        `SELECT m.comision_id, m.id, m.url, m.archivo, ${VERSION} AS version
         FROM material m JOIN comisiones c ON c.id = m.comision_id
         WHERE c.seguida = 1 AND c.material_leido_el IS NOT NULL AND m.tipo = 'archivo'
           AND (m.bajado_de IS NULL OR m.bajado_de <> ${VERSION})
           AND ${first ? 'c.material_bajado_el IS NULL AND m.intentos = 0' : 'c.material_bajado_el IS NOT NULL AND m.intentos < ?'}
         ORDER BY c.orden, m.orden
         LIMIT ?`,
        first ? [limit] : [MAX_DOWNLOAD_ATTEMPTS, limit]
      )
      .map((row) => ({ comisionId: row.comision_id, id: row.id, url: row.url, archivo: row.archivo, version: row.version, first }))
  }

  /** El archivo para bajar ahora, pedido por el usuario. `null` si no es un archivo o ya está al día. */
  one(comisionId: string, id: string): PendingFile | null {
    const row = this.db.get<{ url: string; archivo: string | null; version: string }>(
      `SELECT m.url, m.archivo, ${VERSION} AS version
       FROM material m
       WHERE m.comision_id = ? AND m.id = ? AND m.tipo = 'archivo' AND (m.bajado_de IS NULL OR m.bajado_de <> ${VERSION})`,
      [comisionId, id]
    )
    // Lo que pide el usuario cuenta para el día, no para la primera bajada.
    return row ? { comisionId, id, url: row.url, archivo: row.archivo, version: row.version, first: false } : null
  }

  /**
   * Baja un archivo y anota cómo salió. Devuelve si quedó bajado. Un corte, el freno, la falta de
   * conexión o una sesión que no se pudo recuperar no son culpa del archivo: no cuentan como intento
   * fallido y se lanzan, para que quien baja deje de pedir.
   */
  async download(file: PendingFile, signal: AbortSignal, manual = false): Promise<boolean> {
    try {
      const mode = file.first ? { firstDownload: true } : manual ? { manual: true } : {}
      const bytes = await readAgainIfExpired(() => this.client.download(file.url, signal, mode), this.ensureSession, signal)
      signal.throwIfAborted()
      await this.files.write(file.comisionId, fileName(file.id, file.archivo), bytes)
      await this.db.write((db) =>
        db.run('UPDATE material SET bajado_de = ?, intentos = 0, fallo = NULL WHERE comision_id = ? AND id = ?', [
          file.version,
          file.comisionId,
          file.id
        ])
      )
      return true
    } catch (err) {
      if (signal.aborted || err instanceof NotLoggedInError || (err instanceof MielError && err.kind !== 'unexpected')) throw err
      const motivo = err instanceof Error ? err.message : String(err)
      await this.db.write((db) =>
        db.run('UPDATE material SET intentos = intentos + 1, fallo = ? WHERE comision_id = ? AND id = ?', [motivo, file.comisionId, file.id])
      )
      return false
    }
  }

  /**
   * Da por terminada la primera bajada de las materias que ya intentaron todos sus archivos.
   * Devuelve sus números, para avisar "Material cargado".
   */
  async finishFirst(): Promise<string[]> {
    return this.db.write((db) => {
      const done = db
        .all<{ id: string }>(
          `SELECT c.id FROM comisiones c
           WHERE c.seguida = 1 AND c.material_leido_el IS NOT NULL AND c.material_bajado_el IS NULL
             AND NOT EXISTS (SELECT 1 FROM material m WHERE m.comision_id = c.id AND m.tipo = 'archivo'
                               AND (m.bajado_de IS NULL OR m.bajado_de <> ${VERSION}) AND m.intentos = 0)
           ORDER BY c.orden`
        )
        .map((row) => row.id)
      for (const id of done) db.run('UPDATE comisiones SET material_bajado_el = ? WHERE id = ?', [this.now().toISOString(), id])
      return done
    })
  }

  /**
   * Borra de la PC lo que ya no está en la base: lo que el docente sacó o renombró y las materias que
   * ya no figuran en MIeL. Las que se dejaron de seguir conservan su material. No tiene que correr
   * mientras se baja algo.
   */
  async cleanup(): Promise<void> {
    const expected = new Map<string, Set<string>>()
    for (const row of this.db.all<{ comision_id: string; id: string; archivo: string | null }>(
      "SELECT comision_id, id, archivo FROM material WHERE tipo = 'archivo'"
    )) {
      const names = expected.get(row.comision_id) ?? new Set<string>()
      names.add(fileName(row.id, row.archivo))
      expected.set(row.comision_id, names)
    }
    const comisiones = new Set(this.db.all<{ id: string }>('SELECT id FROM comisiones').map((row) => row.id))

    for (const [comisionId, names] of await this.files.list()) {
      if (!comisiones.has(comisionId)) {
        await this.files.remove(comisionId)
        continue
      }
      for (const name of names) {
        if (!expected.get(comisionId)?.has(name)) await this.files.remove(comisionId, name)
      }
    }
  }
}

/**
 * Nombre en la PC: el número de MIeL, único en la comisión, y el nombre del archivo sin lo que
 * Windows no acepta. Se recorta por el principio para no perder la extensión.
 */
export function fileName(id: string, archivo: string | null): string {
  const clean = (archivo ?? '')
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, '_')
    .replace(/[. ]+$/, '')
    .slice(-120)
  return `${id}-${clean || 'archivo'}`
}
