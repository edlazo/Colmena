import type { CalendarState } from '../../shared/calendar'
import { GoogleAuthError, type GoogleAuth } from './google-auth'
import { GoogleError } from './google-calendar'

type Listener = (state: CalendarState) => void

export interface CalendarServiceOptions {
  /** `null` si la app se armó sin el cliente de Google: la sección queda escondida. */
  auth: GoogleAuth | null
  /** Lo cumple `CalendarSync`. */
  sync: { run(): Promise<void>; count(): number; forget(): Promise<void>; remove(): Promise<void> }
  /** Abre el navegador para autorizar y espera la respuesta. Se corta con `signal`. */
  login: (signal: AbortSignal) => Promise<void>
  now?: () => Date
}

/** Google ya no acepta el permiso: se revocó o venció. */
const isExpired = (err: unknown) => err instanceof GoogleAuthError || (err instanceof GoogleError && err.status === 401)

/**
 * La conexión con Google Calendar: conectar, desconectar y sincronizar después de cada vuelta.
 * Las sincronizaciones no se pisan: si se pide una mientras corre otra, se hace una más al terminar.
 */
export class CalendarService {
  private readonly auth: GoogleAuth | null
  private readonly sync: CalendarServiceOptions['sync']
  private readonly login: CalendarServiceOptions['login']
  private readonly now: () => Date
  private readonly listeners = new Set<Listener>()
  private state: CalendarState
  private cancelLogin: AbortController | null = null
  private running: Promise<void> | null = null
  private again = false
  private disconnecting = false

  constructor(options: CalendarServiceOptions) {
    this.auth = options.auth
    this.sync = options.sync
    this.login = options.login
    this.now = options.now ?? (() => new Date())
    this.state = this.auth ? { status: 'disconnected' } : { status: 'unavailable' }
  }

  /** Al abrir la app: sigue como quedó (conectada, con el permiso vencido o con el calendario sin borrar). */
  async start(): Promise<void> {
    const account = await this.auth?.account()
    if (!account) return
    if (account.leftover) return this.set({ status: 'leftover', reason: account.leftover })
    if (!account.refresh) return this.set({ status: 'expired', email: account.email, syncedAt: account.syncedAt })
    this.set({ status: 'connected', email: account.email, eventos: this.sync.count(), syncedAt: account.syncedAt, error: null })
    void this.syncNow()
  }

  getState(): CalendarState {
    return this.state
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** "Conectar": autorizar en el navegador y, si sale bien, sincronizar enseguida. */
  async connect(): Promise<void> {
    if (!this.auth || this.state.status === 'connecting') return
    const previous = this.state
    this.cancelLogin = new AbortController()
    this.set({ status: 'connecting' })
    try {
      await this.login(this.cancelLogin.signal)
    } catch {
      // Cancelado, o se cerró el navegador sin autorizar: queda como estaba.
      this.set(previous)
      return
    } finally {
      this.cancelLogin = null
    }
    const account = await this.auth.account()
    // Otra cuenta arma su propio calendario: los eventos anotados eran del otro.
    if (!account?.calendarId) await this.sync.forget()
    this.set({ status: 'connected', email: account?.email ?? null, eventos: this.sync.count(), syncedAt: null, error: null })
    await this.syncNow()
  }

  cancel(): void {
    this.cancelLogin?.abort()
  }

  /**
   * "Desconectar", y también antes de borrar los datos de la cuenta: borra de Google el calendario
   * "Colmena" entero y el permiso. Si el calendario no se puede borrar (sin internet, o sin permiso),
   * queda anotado para avisar que hay que borrarlo a mano.
   */
  async disconnect(): Promise<void> {
    if (!this.auth) return
    this.cancel()
    // Ninguna sincronización arranca mientras se desconecta: una que insertara en el medio podría
    // armar otro "Colmena" que quedaría sin dueño.
    this.disconnecting = true
    try {
      while (this.running) await this.running
      const account = await this.auth.account()
      if (!account || account.leftover) return
      let leftover: 'offline' | 'expired' | undefined
      try {
        await this.sync.remove()
      } catch (err) {
        leftover = isExpired(err) ? 'expired' : 'offline'
        await this.sync.forget()
      }
      // El id del calendario que quedó se guarda: volver a conectar la misma cuenta lo sigue usando.
      await this.auth.disconnect(leftover, account.calendarId)
      this.set(leftover ? { status: 'leftover', reason: leftover } : { status: 'disconnected' })
    } finally {
      this.disconnecting = false
    }
  }

  /** "Ya lo borré": el calendario que quedó en Google ya no está. */
  async dismiss(): Promise<void> {
    if (this.state.status !== 'leftover') return
    await this.auth?.disconnect()
    this.set({ status: 'disconnected' })
  }

  /** Después de cada vuelta. Solo si hay una cuenta conectada. */
  async syncNow(): Promise<void> {
    if (this.state.status !== 'connected' || this.disconnecting) return
    if (this.running) {
      this.again = true
      return this.running
    }
    this.running = this.runOnce().finally(() => (this.running = null))
    await this.running
    if (this.again) {
      this.again = false
      await this.syncNow()
    }
  }

  private async runOnce(): Promise<void> {
    try {
      await this.sync.run()
      const syncedAt = this.now().toISOString()
      await this.auth?.update({ syncedAt })
      if (this.state.status === 'connected') this.set({ ...this.state, eventos: this.sync.count(), syncedAt, error: null })
    } catch (err) {
      if (this.state.status !== 'connected') return
      if (isExpired(err)) {
        this.set({ status: 'expired', email: this.state.email, syncedAt: this.state.syncedAt })
        return
      }
      console.error('No se pudo sincronizar Google Calendar', err)
      this.set({ ...this.state, error: 'No se pudo cargar en Google Calendar. Se vuelve a intentar después de la próxima vuelta.' })
    }
  }

  private set(state: CalendarState): void {
    this.state = state
    for (const listener of this.listeners) listener(state)
  }
}
