import type { AccountData } from '../src/core/auth/account-data'
import type { CredentialStore, Credentials } from '../src/core/auth/credential-store'
import { MielError, type MielRequest, type MielResponse, type MielSession } from '../src/core/miel/session'

/** MIeL de mentira en memoria: una cuenta válida, una bloqueada y una sesión por cookie. */
export class FakeMiel implements MielSession {
  readonly requests: MielRequest[] = []
  valid: Credentials = { usuario: 'alumno', clave: 'correcta', sitio: 'miel' }
  blockedUser = 'bloqueado'
  down = false
  /** Estado con el que responden las páginas; distinto de 200 simula a MIeL en mantenimiento. */
  pageStatus = 200
  persisted = 0

  private cookie = false
  private logged = false
  private page: string | null = null

  async request(req: MielRequest): Promise<MielResponse> {
    // Se registra la ruta sin el `?_=hora` que agrega el sitio para evitar la caché.
    const path = req.path.split('?')[0] ?? req.path
    this.requests.push({ ...req, path })
    if (this.down) throw new MielError('network', 'No se pudo conectar con MIeL')

    this.cookie = true
    if (!req.ajax) {
      if (this.pageStatus !== 200) return { status: this.pageStatus, body: '' }
      this.page = path
    }
    if (path === '/principal/event/isLogged/') {
      return { status: 200, body: this.logged ? '1' : '0' }
    }
    if (path === '/principal/event/login/' && req.method === 'POST') {
      const { usuario, clave } = req.form ?? {}
      if (usuario === this.blockedUser) return { status: 200, body: '{"estado":3}' }
      if (usuario === this.valid.usuario && clave === this.valid.clave) {
        this.logged = true
        return { status: 200, body: '{"estado":0}' }
      }
      return { status: 200, body: '{"estado":1}' }
    }
    return { status: 200, body: '<html></html>' }
  }

  currentPage(): string | null {
    return this.page
  }

  async hasCookies(): Promise<boolean> {
    return this.cookie
  }

  async persist(): Promise<void> {
    this.persisted++
  }

  async clear(): Promise<void> {
    this.cookie = false
    this.logged = false
    this.page = null
  }

  /** La app se cerró y se volvió a abrir: quedan las cookies, no hay ninguna página abierta. */
  reopenApp(): void {
    this.page = null
    this.requests.length = 0
  }

  /** La sesión vence de un día para el otro: la cookie sigue, MIeL ya no la reconoce. */
  expire(): void {
    this.logged = false
  }

  get logins(): MielRequest[] {
    return this.requests.filter((r) => r.path === '/principal/event/login/')
  }
}

export class MemoryCredentialStore implements CredentialStore {
  saved: Credentials | null

  constructor(saved: Credentials | null = null) {
    this.saved = saved
  }

  async load(): Promise<Credentials | null> {
    return this.saved
  }

  async save(credentials: Credentials): Promise<void> {
    this.saved = credentials
  }

  async clear(): Promise<void> {
    this.saved = null
  }
}

/** Datos de la cuenta en memoria: recuerda de quién son y cuántas veces se borraron. */
export class MemoryAccountData implements AccountData {
  owner: string | null = null
  wipes = 0
  failWipe = false

  async claim(usuario: string): Promise<void> {
    // Igual que DatabaseAccountData: el mismo usuario sin importar mayúsculas ni espacios.
    if (this.owner !== null && this.owner.trim().toLowerCase() !== usuario.trim().toLowerCase()) this.wipes++
    this.owner = usuario
  }

  async wipe(): Promise<void> {
    if (this.failWipe) throw new Error('el archivo está en uso')
    this.owner = null
    this.name = null
    this.wipes++
  }

  /** Lo que guardaría una vuelta al leer la página principal. */
  name: string | null = null

  nombre(): string | null {
    return this.name
  }
}
