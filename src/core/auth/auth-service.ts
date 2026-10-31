import type { AuthState, SitioMiel } from '../../shared/auth'
import type { MielClient } from '../miel/client'
import { MielError, type MielSession } from '../miel/session'
import type { AccountData } from './account-data'
import type { CredentialStore, Credentials } from './credential-store'

type Listener = (state: AuthState) => void

export class AuthService {
  private readonly client: MielClient
  private readonly session: MielSession
  private readonly credentials: CredentialStore
  private readonly data: AccountData
  private readonly useSite: (sitio: SitioMiel) => void
  private readonly listeners = new Set<Listener>()
  private state: AuthState = { status: 'signedOut' }
  private inFlight: Promise<AuthState> | null = null

  /** `useSite` apunta la sesión al MIeL elegido; se llama antes de hablar con MIeL. */
  constructor(client: MielClient, session: MielSession, credentials: CredentialStore, data: AccountData, useSite: (sitio: SitioMiel) => void = () => {}) {
    this.client = client
    this.session = session
    this.credentials = credentials
    this.data = data
    this.useSite = useSite
  }

  getState(): AuthState {
    return this.state
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /**
   * Retoma la sesión con lo guardado en la PC. Se llama al abrir la app
   * y cuando el usuario toca "Reintentar".
   */
  resume(): Promise<AuthState> {
    return this.exclusive(async () => {
      const saved = await this.credentials.load()
      if (!saved) {
        await this.session.clear()
        return this.setState({ status: 'signedOut' })
      }

      this.setState({ status: 'signingIn', usuario: saved.usuario })
      this.useSite(saved.sitio)
      try {
        // La sesión de MIeL vence sola de un día para el otro; si sigue viva no hace falta entrar de nuevo.
        if ((await this.session.hasCookies()) && (await this.client.isLogged())) {
          await this.data.claim(accountKey(saved))
          return this.setState({ status: 'signedIn', usuario: saved.usuario })
        }
        return await this.login(saved, false)
      } catch (err) {
        return this.setState({ status: 'offline', usuario: saved.usuario, detalle: describe(err) })
      }
    })
  }

  /** Inicio de sesión con los datos que el usuario acaba de escribir. */
  signIn(usuario: string, clave: string, sitio: SitioMiel = 'miel'): Promise<AuthState> {
    return this.exclusive(async () => {
      this.setState({ status: 'signingIn', usuario })
      this.useSite(sitio)
      try {
        return await this.login({ usuario, clave, sitio }, true)
      } catch (err) {
        return this.setState({ status: 'signedOut', detalle: describe(err) })
      }
    })
  }

  /** Olvida las credenciales y la sesión guardadas en esta PC, y borra los datos de la cuenta. */
  signOut(): Promise<AuthState> {
    return this.exclusive(async () => {
      try {
        await this.forget()
        await this.data.wipe()
        return this.setState({ status: 'signedOut' })
      } catch (err) {
        // La sesión se da por cerrada igual: la interfaz no puede seguir en "Conectado".
        // Si quedaron datos, la próxima cuenta que entre los borra antes de usar la base.
        return this.setState({
          status: 'signedOut',
          detalle: `La sesión se cerró, pero no se pudo borrar todo de esta PC: ${describe(err)}`
        })
      }
    })
  }

  private async login(credentials: Credentials, manual: boolean): Promise<AuthState> {
    const { usuario } = credentials
    const result = await this.client.login(usuario, credentials.clave)

    if (result === 'ok') {
      await this.data.claim(accountKey(credentials))
      await this.credentials.save(credentials)
      await this.session.persist()
      return this.setState({ status: 'signedIn', usuario })
    }

    // Credenciales rechazadas: se borran para que ningún reintento automático pueda bloquear la cuenta.
    // Los datos de la cuenta se conservan: puede ser solo un cambio de contraseña.
    await this.forget()
    return this.setState(result === 'rejected' ? { status: 'rejected', usuario, manual } : { status: 'blocked', usuario })
  }

  private async forget(): Promise<void> {
    await this.credentials.clear()
    await this.session.clear()
  }

  /** Nunca corren dos operaciones de sesión a la vez: la segunda recibe el resultado de la primera. */
  private exclusive(operation: () => Promise<AuthState>): Promise<AuthState> {
    this.inFlight ??= operation().finally(() => {
      this.inFlight = null
    })
    return this.inFlight
  }

  /** Después de cada vuelta: si llegó el nombre de la persona (o cambió), la interfaz se entera. */
  refreshNombre(): void {
    const s = this.state
    if ((s.status === 'signedIn' || s.status === 'offline') && (s.nombre ?? null) !== this.data.nombre()) this.setState(s)
  }

  private setState(state: AuthState): AuthState {
    // Con sesión, el estado lleva el nombre guardado: la interfaz lo muestra en vez del usuario.
    if (state.status === 'signedIn' || state.status === 'offline') {
      const nombre = this.data.nombre()
      const { nombre: _old, ...rest } = state
      state = nombre ? { ...rest, nombre } : rest
    }
    this.state = state
    for (const listener of this.listeners) listener(state)
    return state
  }
}

/**
 * De quién son los datos guardados. El mismo usuario en el MIeL de ingreso es otra cuenta: sus datos no
 * se mezclan. Las del MIeL de la carrera quedan como antes, solo con el usuario.
 */
function accountKey({ usuario, sitio }: Credentials): string {
  return sitio === 'ingreso' ? `ingreso:${usuario}` : usuario
}

function describe(err: unknown): string {
  if (err instanceof MielError) return err.message
  return `Error interno: ${err instanceof Error ? err.message : String(err)}`
}
