import type { AppDatabase } from '../db/database'
import { NotLoggedInError, readAgainIfExpired } from '../miel/pages'
import { MielError } from '../miel/session'
import { formatOf } from './material-service'
import { fileName, textName } from './names'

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
  /**
   * Dónde se guarda el texto de los PDF, para la búsqueda, y cómo se saca de un archivo bajado. Va
   * en su propia carpeta, no al lado del material. Sin esto, no se guarda el texto.
   */
  texts?: { files: MaterialFiles; extract: (path: string) => Promise<string> }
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
  private readonly texts: MaterialDownloaderOptions['texts']
  private readonly now: () => Date

  constructor(options: MaterialDownloaderOptions) {
    this.db = options.db
    this.client = options.client
    this.files = options.files
    this.ensureSession = options.ensureSession
    this.texts = options.texts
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
      const name = fileName(file.id, file.archivo)
      await this.files.write(file.comisionId, name, bytes)
      // El texto va antes de marcarlo bajado: así un PDF bajado siempre tiene el texto de su versión.
      if (formatOf('archivo', file.archivo) === 'pdf') await this.saveText(file.comisionId, name)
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
   * Guarda el texto de un PDF bajado. Uno roto o protegido queda con el texto vacío: no aparece al
   * buscar por su contenido, y no se vuelve a intentar. Si el texto no se puede guardar, la bajada vale igual.
   */
  private async saveText(comisionId: string, name: string): Promise<void> {
    if (!this.texts) return
    let text = ''
    try {
      text = await this.texts.extract(this.files.path(comisionId, name))
    } catch (err) {
      console.warn('No se pudo leer el texto del PDF', name, err)
    }
    try {
      await this.texts.files.write(comisionId, textName(name), new TextEncoder().encode(text))
    } catch (err) {
      console.warn('No se pudo guardar el texto del PDF', name, err)
      // Que no quede el texto de una versión anterior; se vuelve a sacar después de otra vuelta.
      await this.texts.files.remove(comisionId, textName(name)).catch(() => {})
    }
  }

  /**
   * Saca el texto de los PDF bajados que no lo tienen: los que se bajaron antes de que la búsqueda
   * mirara adentro de los PDF, o los que no se pudieron guardar. No tiene que correr mientras se baja algo.
   */
  async fillTexts(signal: AbortSignal): Promise<void> {
    if (!this.texts) return
    const saved = await this.texts.files.list()
    for (const row of this.db.all<{ comision_id: string; id: string; archivo: string | null }>(
      `SELECT m.comision_id, m.id, m.archivo FROM material m WHERE m.tipo = 'archivo' AND m.bajado_de = ${VERSION}`
    )) {
      const name = fileName(row.id, row.archivo)
      if (formatOf('archivo', row.archivo) !== 'pdf' || saved.get(row.comision_id)?.includes(textName(name))) continue
      signal.throwIfAborted()
      await this.saveText(row.comision_id, name)
    }
  }

  /** Al cerrar sesión: borra los textos de los PDF. */
  async wipeTexts(): Promise<void> {
    if (!this.texts) return
    for (const comisionId of (await this.texts.files.list()).keys()) await this.texts.files.remove(comisionId)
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

    const prune = async (store: MaterialFiles, keep: (name: string) => string) => {
      for (const [comisionId, names] of await store.list()) {
        if (!comisiones.has(comisionId)) {
          await store.remove(comisionId)
          continue
        }
        const wanted = new Set([...(expected.get(comisionId) ?? [])].map(keep))
        for (const name of names) {
          if (!wanted.has(name)) await store.remove(comisionId, name)
        }
      }
    }
    await prune(this.files, (name) => name)
    // Los textos siguen a sus archivos.
    if (this.texts) await prune(this.texts.files, textName)
  }
}
