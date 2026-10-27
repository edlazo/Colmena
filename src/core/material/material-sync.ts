import { MielError } from '../miel/session'
import { abortableWait } from '../sync/round'
import type { MaterialDownloader, MaterialFiles, PendingFile } from './downloader'

/** Archivos nuevos o cambiados que se bajan como mucho en una vuelta. */
export const MAX_NEW_PER_ROUND = 5

/** Con el día por encima de esto no se bajan archivos nuevos: lo que queda es para las vueltas. */
export const DAY_BUDGET = 250

/** Entre un archivo y el siguiente, igual que entre páginas. */
const WAIT_MS = { min: 3_000, max: 15_000 }

/** Cada cuánto se fija si terminó la vuelta, cuando la primera bajada le cede el paso. */
const ROUND_POLL_MS = 2_000

export interface MaterialSyncOptions {
  downloader: MaterialDownloader
  files: MaterialFiles
  /** Si hay una vuelta de sincronización corriendo: la primera bajada la espera. */
  roundRunning: () => boolean
  /** Peticiones que ya salieron hoy, para el presupuesto de lo nuevo. */
  requestsToday: () => number
  /** Peticiones que le quedan a la vuelta en curso: pasarse activa el freno hasta el día siguiente. */
  roundRoom: () => number
  /** Se llama cada vez que cambia el estado de un archivo. */
  onChange?: () => void
  /** Se llama con las materias que terminan su primera bajada, para avisar "Material cargado". */
  onLoaded?: (comisionIds: string[]) => void
  wait?: (ms: number, signal: AbortSignal) => Promise<void>
  random?: () => number
}

/**
 * Cuándo se baja el material. La primera bajada de cada materia va aparte de las vueltas y se
 * hace de una vez; después, lo nuevo y lo que cambió se baja dentro de cada vuelta, con lo que
 * sobra del día. "Bajar ahora" baja en el momento, como pedido del usuario.
 */
export class MaterialSync {
  private readonly downloader: MaterialDownloader
  private readonly files: MaterialFiles
  private readonly roundRunning: () => boolean
  private readonly requestsToday: () => number
  private readonly roundRoom: () => number
  private readonly onChange: () => void
  private readonly onLoaded: (comisionIds: string[]) => void
  private readonly wait: (ms: number, signal: AbortSignal) => Promise<void>
  private readonly random: () => number
  private abort = new AbortController()
  private first: Promise<void> | null = null
  private downloading: { comisionId: string; id: string } | null = null
  /** Las bajadas van de a una: dos a la vez pisarían el mismo archivo y lo que muestra `current()`. */
  private queue: Promise<void> = Promise.resolve()

  constructor(options: MaterialSyncOptions) {
    this.downloader = options.downloader
    this.files = options.files
    this.roundRunning = options.roundRunning
    this.requestsToday = options.requestsToday
    this.roundRoom = options.roundRoom
    this.onChange = options.onChange ?? (() => {})
    this.onLoaded = options.onLoaded ?? (() => {})
    this.wait = options.wait ?? abortableWait
    this.random = options.random ?? Math.random
  }

  /** El archivo que se está bajando, para mostrarlo como "bajando". */
  current(): { comisionId: string; id: string } | null {
    return this.downloading
  }

  /**
   * Dentro de una vuelta, después de leer las páginas: lo nuevo y lo que cambió, si sobra en el día.
   * No lanza: un archivo que no se pudo bajar se reintenta en otra vuelta.
   */
  async downloadNew(signal: AbortSignal): Promise<void> {
    const room = Math.min(MAX_NEW_PER_ROUND, DAY_BUDGET - this.requestsToday(), this.roundRoom())
    for (const file of this.downloader.pending(false, room)) {
      try {
        await this.wait(this.pause(), signal)
        await this.fetch(file, signal)
      } catch {
        return
      }
    }
  }

  /**
   * Al terminar una vuelta: arranca la primera bajada de las materias que la necesiten. No hace
   * falta esperarla; la promesa se cumple cuando termina o se corta.
   */
  afterRound(): Promise<void> {
    this.first ??= this.runFirst(this.abort.signal).finally(() => {
      this.first = null
    })
    return this.first
  }

  /** "Bajar ahora". No hace nada si el archivo ya está al día o no es un archivo. */
  async downloadNow(comisionId: string, id: string): Promise<void> {
    const file = this.downloader.one(comisionId, id)
    if (file) await this.fetch(file, this.abort.signal, true)
  }

  /** Corta la bajada en curso y espera a que termine. */
  async stop(): Promise<void> {
    const running = this.first
    this.abort.abort()
    // La señal nueva va enseguida: una bajada que arranque mientras esta termina no nace cortada.
    this.abort = new AbortController()
    await running
  }

  /** Al cerrar sesión: corta la bajada y borra todo el material de la PC. */
  async wipe(): Promise<void> {
    await this.stop()
    for (const comisionId of (await this.files.list()).keys()) await this.files.remove(comisionId)
    await this.downloader.wipeTexts()
  }

  private async runFirst(signal: AbortSignal): Promise<void> {
    try {
      for (let file = this.next(); file; file = this.next()) {
        // La vuelta va primero: la bajada sigue cuando termina.
        while (this.roundRunning()) await this.wait(ROUND_POLL_MS, signal)
        await this.wait(this.pause(), signal)
        await this.fetch(file, signal)
        // Cada materia se da por cargada apenas termina su último archivo, no al final de todas.
        await this.finishFirst()
      }
      await this.finishFirst()
      await this.downloader.cleanup()
      await this.downloader.fillTexts(signal)
    } catch (err) {
      // Un corte o el freno dejan la bajada a medias: sigue después de la próxima vuelta.
      if (!signal.aborted && !(err instanceof MielError && err.kind === 'braked')) console.error('No se pudo bajar el material', err)
    } finally {
      this.onChange()
    }
  }

  private async finishFirst(): Promise<void> {
    const done = await this.downloader.finishFirst()
    if (done.length > 0) this.onLoaded(done)
  }

  private next(): PendingFile | null {
    return this.downloader.pending(true, 1)[0] ?? null
  }

  private fetch(file: PendingFile, signal: AbortSignal, manual = false): Promise<void> {
    const run = this.queue.then(async () => {
      // Mientras esperaba su turno, otra bajada pudo haberlo traído.
      if (!this.downloader.one(file.comisionId, file.id)) return
      this.downloading = { comisionId: file.comisionId, id: file.id }
      this.onChange()
      try {
        await this.downloader.download(file, signal, manual)
      } finally {
        this.downloading = null
        this.onChange()
      }
    })
    this.queue = run.catch(() => {})
    return run
  }

  private pause(): number {
    return WAIT_MS.min + this.random() * (WAIT_MS.max - WAIT_MS.min)
  }
}
