import type { SyncState } from '../../shared/sync'
import { IncompleteRoundError } from './round'
import type { SyncSchedule } from './schedule'

/** Dónde queda anotado cuándo terminó la última vuelta, para no repetirla al reabrir la app. */
export interface SyncHistory {
  lastRoundAt(): Date | null
  recordRound(at: Date): Promise<void>
}

export interface SyncLoopOptions {
  schedule: SyncSchedule
  /** Una vuelta de sincronización. La señal se corta si la sincronización se detiene. */
  round: (signal: AbortSignal) => Promise<void>
  history: SyncHistory
  /**
   * `false` deja solo las vueltas que pide el usuario. Sirve para trabajar en la app
   * contra el MIeL real sin que sincronice sola cada vez que se abre.
   */
  automatic?: boolean
  now?: () => Date
}

type Listener = (state: SyncState) => void

/** Dispara las vueltas de sincronización en los horarios que marca `SyncSchedule`. */
export class SyncLoop {
  private readonly schedule: SyncSchedule
  private readonly round: (signal: AbortSignal) => Promise<void>
  private readonly history: SyncHistory
  private readonly automatic: boolean
  private readonly now: () => Date
  private readonly listeners = new Set<Listener>()
  private state: SyncState = { status: 'stopped' }
  private active = false
  private timer: ReturnType<typeof setTimeout> | null = null
  /** La vuelta que se dispara al abrir la app no se posterga por una pausa. */
  private ignorePause = false
  private running: Promise<void> | null = null
  private abort: AbortController | null = null
  private lastError: string | null = null

  constructor(options: SyncLoopOptions) {
    this.schedule = options.schedule
    this.round = options.round
    this.history = options.history
    this.automatic = options.automatic ?? true
    this.now = options.now ?? (() => new Date())
  }

  getState(): SyncState {
    return this.state
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Empieza a sincronizar. Se llama cuando hay una sesión iniciada. */
  start(): void {
    if (this.active) return
    this.active = true
    this.lastError = null
    if (this.running) return
    this.idle(() => this.schedule.onOpen(this.now(), this.history.lastRoundAt()), true)
  }

  /**
   * Deja de sincronizar y corta la vuelta en curso. Se llama cuando la sesión se cierra o se
   * pierde. La promesa se cumple cuando esa vuelta terminó: recién ahí se puede borrar o
   * cerrar la base sin que un guardado tardío la pise.
   */
  stop(): Promise<void> {
    this.active = false
    this.clearTimer()
    this.abort?.abort()
    this.setState({ status: 'stopped' })
    return this.running ?? Promise.resolve()
  }

  /** Vuelta pedida por el usuario: corre en el momento, a cualquier hora. */
  async syncNow(): Promise<SyncState> {
    if (this.active) await this.run(true)
    return this.state
  }

  /**
   * Recalcula la espera con la hora actual. Se llama cuando la PC vuelve de estar
   * suspendida: si pasó mucho desde la última vuelta, sincroniza enseguida.
   */
  refresh(): void {
    if (!this.active || this.running || !this.automatic) return
    this.arm(this.schedule.onOpen(this.now(), this.history.lastRoundAt()), false)
  }

  /** Queda esperando la próxima vuelta automática, o solo el botón si están apagadas. */
  private idle(next: () => Date, ignorePause: boolean): void {
    if (this.automatic) {
      this.arm(next(), ignorePause)
      return
    }
    this.clearTimer()
    this.setState({ status: 'manualOnly', lastAt: this.lastAt(), lastError: this.lastError })
  }

  private arm(at: Date, ignorePause: boolean): void {
    this.clearTimer()
    this.ignorePause = ignorePause
    this.setState({
      status: 'waiting',
      nextAt: at.toISOString(),
      lastAt: this.lastAt(),
      lastError: this.lastError
    })
    this.timer = setTimeout(() => this.onTimer(), Math.max(0, at.getTime() - this.now().getTime()))
  }

  private onTimer(): void {
    this.timer = null
    const now = this.now()
    // Si la PC estuvo suspendida, el aviso puede llegar de noche o en una pausa: ahí no se sincroniza.
    const allowed = this.schedule.isDaytime(now) && (this.ignorePause || !this.schedule.inPause(now))
    if (!allowed) {
      this.arm(this.schedule.nextAfter(now), false)
      return
    }
    void this.run(false)
  }

  private run(manual: boolean): Promise<void> {
    this.running ??= this.runRound(manual).finally(() => {
      this.running = null
    })
    return this.running
  }

  private async runRound(manual: boolean): Promise<void> {
    this.clearTimer()
    const abort = new AbortController()
    this.abort = abort
    this.setState({ status: 'running', manual, lastAt: this.lastAt() })

    // Solo cuenta como sincronización una vuelta que terminó, aunque haya fallado alguna
    // sección. Si falló entera no se anota: al reabrir la app se vuelve a intentar enseguida.
    let completed = false
    try {
      await this.round(abort.signal)
      this.lastError = null
      completed = true
    } catch (err) {
      this.lastError = err instanceof Error ? err.message : String(err)
      completed = err instanceof IncompleteRoundError
    }

    this.abort = null
    const finished = this.now()
    if (completed && !abort.signal.aborted) {
      try {
        await this.history.recordRound(finished)
      } catch (err) {
        this.lastError ??= err instanceof Error ? err.message : String(err)
      }
    }

    if (this.active) this.idle(() => this.schedule.nextAfter(finished), false)
    else this.setState({ status: 'stopped' })
  }

  private lastAt(): string | null {
    return this.history.lastRoundAt()?.toISOString() ?? null
  }

  private clearTimer(): void {
    if (this.timer !== null) clearTimeout(this.timer)
    this.timer = null
  }

  private setState(state: SyncState): void {
    this.state = state
    for (const listener of this.listeners) listener(state)
  }
}
