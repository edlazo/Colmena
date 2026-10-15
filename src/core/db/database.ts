import initSqlJs, { type Database, type SqlJsStatic, type SqlValue } from 'sql.js'
import { seal, unseal } from './cipher'
import { MIGRATIONS } from './migrations'

export type Row = Record<string, SqlValue>
export type Params = SqlValue[]

/** Dónde queda guardado el archivo encriptado. La implementación real es un archivo en disco. */
export interface BlobStorage {
  /** Devuelve `null` si todavía no hay nada guardado. */
  read(): Promise<Uint8Array | null>
  write(data: Uint8Array): Promise<void>
}

/** Operaciones disponibles dentro de `AppDatabase.write`. */
export interface Writer {
  run(sql: string, params?: Params): void
  all<T extends Row = Row>(sql: string, params?: Params): T[]
  get<T extends Row = Row>(sql: string, params?: Params): T | undefined
}

export interface OpenOptions {
  storage: BlobStorage
  /** Clave de 32 bytes con la que se encripta el archivo. */
  key: Uint8Array
  now?: () => Date
}

export const SettingKey = {
  /** Momento en que se creó la base: la primera sincronización trae solo lo posterior. */
  installedAt: 'instalada_el',
  /** Usuario de MIeL al que pertenecen los datos. */
  owner: 'usuario',
  /** Momento en que terminó la última vuelta de sincronización. */
  lastRoundAt: 'ultima_vuelta',
  /** Última vez que se revisaron las prácticas y el calendario, que no tienen contador. */
  lastFullCheckAt: 'ultima_revision_completa',
  /** Primera lectura del calendario; antes de eso todos los eventos cuentan como previos. */
  calendarReadAt: 'calendario_leido_el',
  /** Cuándo se cerró la app por última vez: lo que llega después se resume al abrirla. */
  closedAt: 'app_cerrada_el',
  /** Nombre de la persona como lo muestra MIeL ("APELLIDO, NOMBRES"), para mostrarlo en vez del usuario. */
  nombre: 'nombre'
} as const

let sqlJs: Promise<SqlJsStatic> | null = null

/**
 * Base de datos SQLite que vive en memoria y se guarda en disco como un único
 * archivo encriptado completo. En disco nunca hay nada sin encriptar.
 */
export class AppDatabase implements Writer {
  private readonly sql: SqlJsStatic
  private readonly storage: BlobStorage
  private readonly key: Uint8Array
  private readonly now: () => Date
  private sqlite: Database
  /** Los cambios y los guardados corren de a uno, en orden. */
  private queue: Promise<void> = Promise.resolve()

  private constructor(sql: SqlJsStatic, options: OpenOptions) {
    this.sql = sql
    this.storage = options.storage
    this.key = options.key
    this.now = options.now ?? (() => new Date())
    this.sqlite = new sql.Database()
  }

  /**
   * Abre la base guardada, o crea una vacía si no hay ninguna.
   * Lanza `UnreadableDataError` si el archivo no se puede desencriptar con esta clave.
   */
  static async open(options: OpenOptions): Promise<AppDatabase> {
    sqlJs ??= initSqlJs()
    const db = new AppDatabase(await sqlJs, options)
    const sealed = await options.storage.read()
    await db.load(sealed === null ? null : unseal(options.key, sealed))
    return db
  }

  all<T extends Row = Row>(sql: string, params: Params = []): T[] {
    const statement = this.sqlite.prepare(sql)
    try {
      statement.bind(params)
      const rows: T[] = []
      while (statement.step()) rows.push(statement.getAsObject() as T)
      return rows
    } finally {
      statement.free()
    }
  }

  get<T extends Row = Row>(sql: string, params: Params = []): T | undefined {
    return this.all<T>(sql, params)[0]
  }

  run(sql: string, params: Params = []): void {
    this.sqlite.run(sql, params)
  }

  /** Lee un valor de la tabla de ajustes. */
  setting(key: string): string | null {
    const row = this.get<{ valor: string }>('SELECT valor FROM ajustes WHERE clave = ?', [key])
    return row?.valor ?? null
  }

  /**
   * Aplica cambios en una transacción y los guarda en disco antes de terminar.
   * `change` tiene que ser síncrona; si lanza un error, no queda ningún cambio.
   */
  write<T>(change: (db: Writer) => T): Promise<T> {
    return this.enqueue(async () => {
      this.sqlite.exec('BEGIN')
      let result: T
      try {
        result = change(this)
        this.sqlite.exec('COMMIT')
      } catch (err) {
        this.sqlite.exec('ROLLBACK')
        throw err
      }
      await this.persist()
      return result
    })
  }

  /** Borra todos los datos y deja una base nueva, como recién instalada. */
  wipe(): Promise<void> {
    return this.enqueue(() => this.load(null))
  }

  /** Espera a que termine lo que se esté guardando y cierra la base. */
  async close(): Promise<void> {
    await this.queue
    this.sqlite.close()
  }

  private async load(bytes: Uint8Array | null): Promise<void> {
    this.sqlite.close()
    this.sqlite = new this.sql.Database(bytes)
    this.applyPragmas()
    const migrated = this.migrate()
    const stamped = this.stampInstallDate()
    if (bytes === null || migrated || stamped) await this.persist()
  }

  private migrate(): boolean {
    const current = Number(this.get<{ user_version: number }>('PRAGMA user_version')?.user_version ?? 0)
    if (current > MIGRATIONS.length) {
      throw new Error('La base de datos fue creada por una versión más nueva de la app')
    }

    MIGRATIONS.slice(current).forEach((migration, i) => {
      this.sqlite.exec('BEGIN')
      try {
        this.sqlite.exec(migration)
        this.sqlite.exec(`PRAGMA user_version = ${current + i + 1}`)
        this.sqlite.exec('COMMIT')
      } catch (err) {
        this.sqlite.exec('ROLLBACK')
        throw err
      }
    })
    return current < MIGRATIONS.length
  }

  private stampInstallDate(): boolean {
    if (this.setting(SettingKey.installedAt) !== null) return false
    this.run('INSERT INTO ajustes (clave, valor) VALUES (?, ?)', [SettingKey.installedAt, this.now().toISOString()])
    return true
  }

  private async persist(): Promise<void> {
    const bytes = this.sqlite.export()
    // `export` reabre la base y pierde la configuración de la conexión.
    this.applyPragmas()
    await this.storage.write(seal(this.key, bytes))
  }

  private applyPragmas(): void {
    this.sqlite.exec('PRAGMA foreign_keys = ON')
  }

  private enqueue<T>(task: () => Promise<T>): Promise<T> {
    const result = this.queue.then(task)
    this.queue = result.then(
      () => undefined,
      () => undefined
    )
    return result
  }
}
