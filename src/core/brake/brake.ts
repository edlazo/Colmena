import type { BrakeState } from '../../shared/brake'
import { MielError, type MielRequest } from '../miel/session'

/**
 * Freno de emergencia. Toda petición a MIeL pasa por acá antes de salir: si el freno
 * está activado o la petición pasaría un límite, no sale. Cuando salta, corta también
 * las peticiones que estaban en curso.
 *
 * | Qué detecta                                         | Qué hace                         |
 * | --------------------------------------------------- | -------------------------------- |
 * | MIeL rechaza el usuario o la contraseña             | Se detiene, sin reintentar       |
 * | Más de 2 inicios de sesión en una hora              | Se detiene                       |
 * | La misma página más de 3 veces en una vuelta        | Se detiene                       |
 * | Más de 40 peticiones en una vuelta o 300 en un día  | Se detiene hasta el día siguiente |
 * | Más de 500 descargas de la primera bajada en un día | Se detiene hasta el día siguiente |
 * | 3 errores seguidos (de red o 5xx)                   | Espera 5 minutos, después 15     |
 * | 5 errores seguidos, o MIeL responde 429 o 503       | Se detiene                       |
 * | El usuario toca "Detener todo"                      | Se detiene                       |
 *
 * La primera bajada del material de cada materia pasa una sola vez por cuatrimestre: lleva su
 * propia cuenta y no suma a la del día ni a la de la vuelta. Lo demás la frena igual.
 */

/** Valores iniciales: se ajustan con el uso real. */
export const BRAKE_LIMITS = {
  loginsPerHour: 2,
  samePagePerRound: 3,
  perRound: 40,
  perDay: 300,
  firstDownloadsPerDay: 500,
  /** Errores seguidos a partir de los cuales se espera antes de seguir. */
  coolAfterErrors: 3,
  /** Espera según cuántos errores seguidos hubo: 3, 4, 5... */
  cooldownMinutes: [5, 15, 60],
  stopAfterErrors: 5
} as const

export const LOGIN_PATH = '/principal/event/login/'

/** La petición no sale: el freno está activado o la petición pasaría un límite. */
export class BrakeError extends MielError {
  constructor(message: string) {
    super('braked', message)
    this.name = 'BrakeError'
  }
}

/** Lo que el freno guarda para seguir igual aunque la app se cierre. */
export interface BrakeData {
  state: BrakeState
  /** Día local (`aaaa-mm-dd`) al que corresponde `dayCount`. */
  day: string
  dayCount: number
  /** Descargas de la primera bajada del material en `day`. */
  firstDownloads: number
  /** Inicios de sesión de la última hora. */
  logins: string[]
  errors: number
}

export interface BrakeStore {
  load(): Promise<BrakeData | null>
  save(data: BrakeData): Promise<void>
}

export type RequestOutcome = { status: number } | { failed: true }

export interface BrakeOptions {
  now?: () => Date
  /**
   * Se llama si no se puede guardar el estado del freno. Sin guardar, un "Detener todo"
   * no sobrevive a reiniciar la app: alguien tiene que enterarse.
   */
  onSaveError?: (err: unknown) => void
}

type Listener = (state: BrakeState) => void

const MINUTE = 60_000
const HOUR = 60 * MINUTE

export class Brake {
  private readonly store: BrakeStore
  private readonly now: () => Date
  private readonly onSaveError: (err: unknown) => void
  private readonly listeners = new Set<Listener>()
  private data: BrakeData
  private cut = new AbortController()
  private round: { count: number; pages: Map<string, number> } | null = null
  private expiry: ReturnType<typeof setTimeout> | null = null
  private saving: Promise<void> = Promise.resolve()
  /** Hay conteos de la vuelta en curso sin guardar: se guardan todos juntos al terminarla. */
  private dirty = false

  private constructor(store: BrakeStore, data: BrakeData, options: BrakeOptions) {
    this.store = store
    this.data = data
    this.now = options.now ?? (() => new Date())
    this.onSaveError = options.onSaveError ?? (() => {})
  }

  static async open(store: BrakeStore, options: BrakeOptions = {}): Promise<Brake> {
    const saved = await store.load()
    const brake = new Brake(store, saved ?? { state: { status: 'running' }, day: '', dayCount: 0, firstDownloads: 0, logins: [], errors: 0 }, options)
    brake.refresh()
    brake.scheduleExpiry()
    return brake
  }

  getState(): BrakeState {
    this.refresh()
    return this.data.state
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Peticiones que salieron hoy, sin las de la primera bajada del material. */
  requestsToday(): number {
    return this.data.day === localDay(this.now()) ? this.data.dayCount : 0
  }

  /** Peticiones que le quedan a la vuelta en curso antes de su límite. */
  roundRoom(): number {
    return BRAKE_LIMITS.perRound - (this.round?.count ?? 0)
  }

  /** Señal que se corta cuando el freno salta. Las peticiones en curso la escuchan. */
  get signal(): AbortSignal {
    return this.cut.signal
  }

  /**
   * Se llama antes de cada petición. Si no puede salir lanza `BrakeError`; si saldría
   * pasando un límite, además activa el freno.
   */
  async admit(req: MielRequest): Promise<void> {
    const state = this.getState()
    if (state.status === 'stopped') throw new BrakeError(`Freno de emergencia activado: ${state.motivo}`)
    if (state.status === 'cooling') throw new BrakeError(state.motivo)

    const now = this.now()
    const path = req.path.split('?')[0] ?? req.path
    const round = req.manual ? null : this.round
    this.rollDay(now)

    if (req.firstDownload) {
      if (this.data.firstDownloads >= BRAKE_LIMITS.firstDownloadsPerDay) {
        return this.refuse(`Se llegó a ${BRAKE_LIMITS.firstDownloadsPerDay} descargas de material en el día.`, startOfNextDay(now))
      }
      this.data.firstDownloads++
      return this.save()
    }
    if (this.data.dayCount >= BRAKE_LIMITS.perDay) {
      return this.refuse(`Se llegó a ${BRAKE_LIMITS.perDay} peticiones en el día.`, startOfNextDay(now))
    }
    if (round && round.count >= BRAKE_LIMITS.perRound) {
      return this.refuse(`Una vuelta pasó las ${BRAKE_LIMITS.perRound} peticiones.`, startOfNextDay(now))
    }
    if (round && (round.pages.get(path) ?? 0) >= BRAKE_LIMITS.samePagePerRound) {
      return this.refuse(`Se pidió la misma página más de ${BRAKE_LIMITS.samePagePerRound} veces en una vuelta (${path}).`)
    }
    if (path === LOGIN_PATH) {
      this.data.logins = this.data.logins.filter((at) => now.getTime() - new Date(at).getTime() < HOUR)
      if (this.data.logins.length >= BRAKE_LIMITS.loginsPerHour) {
        return this.refuse(`Hubo más de ${BRAKE_LIMITS.loginsPerHour} inicios de sesión en una hora.`)
      }
      this.data.logins.push(now.toISOString())
    }

    this.data.dayCount++
    if (round) {
      round.count++
      round.pages.set(path, (round.pages.get(path) ?? 0) + 1)
    }
    // Dentro de una vuelta, los conteos se guardan al terminarla. Un inicio de sesión se
    // guarda enseguida: es el límite que cuida que no se bloquee la cuenta.
    if (round && path !== LOGIN_PATH) {
      this.dirty = true
      return
    }
    await this.save()
  }

  /** Se llama con el resultado de cada petición que salió. */
  async record(outcome: RequestOutcome): Promise<void> {
    if ('status' in outcome && (outcome.status === 429 || outcome.status === 503)) {
      const reason = outcome.status === 429 ? 'demasiadas peticiones' : 'servicio no disponible'
      return this.trip(`MIeL respondió ${outcome.status} (${reason}).`)
    }

    // Solo cuentan los errores de red y los 5xx: un 404 (por ejemplo, de una comisión que
    // ya no existe) no dice que MIeL esté fallando.
    const failed = 'failed' in outcome || outcome.status >= 500
    if (!failed) {
      if (this.data.errors === 0) return
      this.data.errors = 0
      return this.save()
    }

    this.data.errors++
    const errors = this.data.errors
    if (errors >= BRAKE_LIMITS.stopAfterErrors) return this.trip(`${errors} errores seguidos al hablar con MIeL.`)
    if (errors >= BRAKE_LIMITS.coolAfterErrors) {
      const minutes = BRAKE_LIMITS.cooldownMinutes[errors - BRAKE_LIMITS.coolAfterErrors] ?? 60
      const until = new Date(this.now().getTime() + minutes * MINUTE)
      return this.change({
        status: 'cooling',
        motivo: `Hubo ${errors} errores seguidos al hablar con MIeL: se vuelve a intentar a las ${clock(until)}.`,
        until: until.toISOString()
      })
    }
    return this.save()
  }

  /** Activa el freno: no sale ninguna petición más y se cortan las que estaban en curso. */
  async trip(motivo: string, until: Date | null = null): Promise<void> {
    await this.change({ status: 'stopped', motivo, since: this.now().toISOString(), until: until?.toISOString() ?? null })
  }

  /**
   * "Reanudar": vuelve a dejar salir peticiones. Olvida los errores seguidos y los inicios de
   * sesión de la última hora: si no, el próximo intento de entrar volvería a frenar enseguida.
   */
  async resume(): Promise<void> {
    this.data.errors = 0
    this.data.logins = []
    await this.change({ status: 'running' })
  }

  /** Las vueltas de sincronización se cuentan aparte para los límites por vuelta. */
  beginRound(): void {
    this.round = { count: 0, pages: new Map() }
  }

  /** Termina la vuelta y guarda los conteos que quedaron pendientes. */
  async endRound(): Promise<void> {
    this.round = null
    if (!this.dirty) return
    this.dirty = false
    await this.save()
  }

  private async refuse(motivo: string, until: Date | null = null): Promise<never> {
    await this.trip(motivo, until)
    throw new BrakeError(`Freno de emergencia activado: ${motivo}`)
  }

  private async change(state: BrakeState): Promise<void> {
    if (state.status !== 'running') {
      // Lo que esté en camino se corta; las peticiones nuevas usan una señal nueva.
      this.cut.abort(new BrakeError(`Freno de emergencia activado: ${state.motivo}`))
      this.cut = new AbortController()
    }
    this.data.state = state
    this.scheduleExpiry()
    await this.save()
    this.emit()
  }

  /** Un freno con hora de fin (límite diario o espera por errores) se levanta solo. */
  private refresh(): void {
    const { state } = this.data
    if (state.status === 'running' || state.until === null) return
    if (this.now().getTime() < new Date(state.until).getTime()) return
    this.data.state = { status: 'running' }
    void this.save()
    this.emit()
  }

  private scheduleExpiry(): void {
    if (this.expiry !== null) clearTimeout(this.expiry)
    this.expiry = null
    const { state } = this.data
    if (state.status === 'running' || state.until === null) return
    const wait = Math.max(0, new Date(state.until).getTime() - this.now().getTime())
    // Los temporizadores no aceptan esperas de más de unos 24 días; un límite diario nunca llega a eso.
    this.expiry = setTimeout(() => this.refresh(), Math.min(wait, 2 ** 31 - 1))
  }

  private rollDay(now: Date): void {
    const day = localDay(now)
    if (this.data.day === day) return
    this.data.day = day
    this.data.dayCount = 0
    this.data.firstDownloads = 0
  }

  private save(): Promise<void> {
    const snapshot = structuredClone(this.data)
    this.dirty = false
    this.saving = this.saving.then(() => this.store.save(snapshot)).catch((err: unknown) => this.onSaveError(err))
    return this.saving
  }

  private emit(): void {
    for (const listener of this.listeners) listener(this.data.state)
  }
}

function localDay(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

function startOfNextDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1)
}

function clock(date: Date): string {
  return new Intl.DateTimeFormat('es-AR', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(date)
}
