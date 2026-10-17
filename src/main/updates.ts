import type { UpdateState } from '../shared/updates'

/** Lo que se usa de `autoUpdater` (electron-updater). */
export interface Updater {
  autoDownload: boolean
  autoInstallOnAppQuit: boolean
  checkForUpdates(): Promise<unknown>
  quitAndInstall(isSilent?: boolean, isForceRunAfter?: boolean): void
  on(event: 'update-available' | 'update-downloaded', listener: (info: { version: string }) => void): unknown
  on(event: 'download-progress', listener: (progress: { percent: number }) => void): unknown
  on(event: 'update-not-available', listener: () => void): unknown
  on(event: 'error', listener: (error: Error) => void): unknown
}

export interface UpdateServiceOptions {
  /** `null` en desarrollo: solo la app instalada se actualiza. */
  updater: Updater | null
  current: string
  /** Avisa que hay una versión lista para instalar. */
  onReady?: (version: string) => void
  /** Si hay una entrega en curso: instalar cierra la app y la cortaría. */
  delivering?: () => boolean
  now?: () => Date
}

/** Además de al abrir la app, se busca una versión nueva una vez por día. */
export const CHECK_EVERY_MS = 24 * 60 * 60_000

/** Si una búsqueda falla (al arrancar Windows a veces todavía no hay red), se reintenta al rato. */
export const RETRY_MS = 15 * 60_000

type Listener = (state: UpdateState) => void

/**
 * Busca versiones nuevas al abrir la app y una vez por día, y las baja en segundo plano. Lista
 * una, se instala con "Actualizar" o sola la próxima vez que se sale de la app.
 */
export class UpdateService {
  private readonly updater: Updater | null
  private readonly current: string
  private readonly onReady: (version: string) => void
  private readonly delivering: () => boolean
  private readonly now: () => Date
  private readonly listeners = new Set<Listener>()
  private state: UpdateState
  private retry: ReturnType<typeof setTimeout> | null = null

  constructor(options: UpdateServiceOptions) {
    this.updater = options.updater
    this.current = options.current
    this.onReady = options.onReady ?? (() => {})
    this.delivering = options.delivering ?? (() => false)
    this.now = options.now ?? (() => new Date())
    this.state = this.updater ? { status: 'idle', current: this.current, checkedAt: null } : { status: 'disabled', current: this.current }
  }

  start(): void {
    const updater = this.updater
    if (!updater) return
    updater.autoDownload = true
    updater.autoInstallOnAppQuit = true
    updater.on('update-available', ({ version }) => this.set({ status: 'downloading', current: this.current, latest: version, percent: 0 }))
    updater.on('download-progress', ({ percent }) => {
      if (this.state.status === 'downloading') this.set({ ...this.state, percent: Math.round(percent) })
    })
    updater.on('update-downloaded', ({ version }) => {
      this.set({ status: 'ready', current: this.current, latest: version })
      this.onReady(version)
    })
    updater.on('update-not-available', () => this.set({ status: 'idle', current: this.current, checkedAt: this.stamp() }))
    updater.on('error', (err) => this.fail(err))
    void this.check()
    setInterval(() => void this.check(), CHECK_EVERY_MS).unref()
  }

  getState(): UpdateState {
    return this.state
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** "Buscar actualizaciones". Mientras baja una o si ya hay una lista, no vuelve a buscar. */
  async check(): Promise<UpdateState> {
    const { status } = this.state
    if (!this.updater || status === 'checking' || status === 'downloading' || status === 'ready') return this.state
    this.set({ status: 'checking', current: this.current })
    try {
      await this.updater.checkForUpdates()
    } catch (err) {
      this.fail(err)
    }
    return this.state
  }

  /**
   * "Actualizar": cierra la app, instala la versión nueva sin preguntar y la vuelve a abrir. Nunca
   * durante una entrega: la versión queda lista y se instala con el próximo "Actualizar" o al salir.
   */
  install(): boolean {
    if (!this.updater || this.state.status !== 'ready' || this.delivering()) return false
    this.updater.quitAndInstall(true, true)
    return true
  }

  private fail(err: unknown): void {
    // Un error al bajar no borra una versión que ya estaba lista.
    if (this.state.status === 'ready') return
    // El detalle (dirección, estado HTTP) va al registro; la ventana muestra un texto llano.
    console.error('No se pudo buscar una versión nueva de Colmena', err)
    const error = err instanceof Error ? err.message : String(err)
    this.set({ status: 'error', current: this.current, checkedAt: this.stamp(), error })
    this.retry ??= setTimeout(() => {
      this.retry = null
      void this.check()
    }, RETRY_MS)
    this.retry.unref?.()
  }

  private set(state: UpdateState): void {
    this.state = state
    for (const listener of this.listeners) listener(state)
  }

  private stamp(): string {
    return this.now().toISOString()
  }
}
