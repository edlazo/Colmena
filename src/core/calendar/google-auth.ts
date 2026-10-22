import { createHash, randomBytes } from 'node:crypto'

/** El permiso de Calendar que pide Colmena: crear su propio calendario y manejar sus eventos. */
export const CALENDAR_SCOPE = 'https://www.googleapis.com/auth/calendar.app.created'

/** Con `openid email`, además, el mail de la cuenta: para mostrar en Cuenta cuál se conectó. */
export const SCOPES = `${CALENDAR_SCOPE} openid email`

const AUTH_URL = 'https://accounts.google.com/o/oauth2/v2/auth'
const TOKEN_URL = 'https://oauth2.googleapis.com/token'
const REVOKE_URL = 'https://oauth2.googleapis.com/revoke'

/** El cliente "Colmena escritorio" del proyecto de Google. En una app de escritorio el secreto no se puede esconder. */
export interface GoogleClient {
  id: string
  secret: string
}

/**
 * Lo que queda en la PC de la cuenta de Google, encriptado como la contraseña de MIeL y fuera de
 * la base: si se borra la base, igual se sabe qué calendario borrar.
 */
export interface GoogleAccount {
  /** El permiso que dura (refresh token); `null` si Google lo dejó de aceptar: hay que volver a conectar. */
  refresh: string | null
  email: string | null
  /** El calendario "Colmena" que creó la app en esta cuenta, cuando ya lo creó. */
  calendarId: string | null
  /** La última vez que se cargó todo en Google (ISO). */
  syncedAt: string | null
  /** Se desconectó sin poder borrar el calendario de Google: sin internet, o sin permiso. */
  leftover?: 'offline' | 'expired'
}

export interface GoogleAccountStore {
  load(): Promise<GoogleAccount | null>
  /** `null` borra lo guardado. */
  save(account: GoogleAccount | null): Promise<void>
}

/** Lee lo guardado. Algo que no se entiende (por ejemplo, de una versión de prueba) cuenta como nada. */
export function parseAccount(text: string | null): GoogleAccount | null {
  try {
    const account = text === null ? null : (JSON.parse(text) as GoogleAccount)
    return account && typeof account === 'object' && 'refresh' in account ? account : null
  } catch {
    return null
  }
}

/** El mail de la cuenta, del `id_token` que Google da con `openid email`. Llega directo de Google por HTTPS. */
function emailFrom(idToken: unknown): string | null {
  if (typeof idToken !== 'string') return null
  try {
    const email: unknown = JSON.parse(Buffer.from(idToken.split('.')[1] ?? '', 'base64url').toString('utf8')).email
    return typeof email === 'string' ? email : null
  } catch {
    return null
  }
}

/** Google ya no acepta el permiso guardado: se revocó o venció. Hay que volver a conectar. */
export class GoogleAuthError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'GoogleAuthError'
  }
}

type FetchFn = (url: string, init: { method: string; headers: Record<string, string>; body: string }) => Promise<{
  ok: boolean
  status: number
  json(): Promise<unknown>
}>

const base64url = (bytes: Buffer) => bytes.toString('base64url')

/** El par PKCE: `verifier` queda en la app, `challenge` viaja en la dirección para autorizar. */
export function pkce(random: (size: number) => Buffer = randomBytes): { verifier: string; challenge: string } {
  const verifier = base64url(random(48))
  return { verifier, challenge: base64url(createHash('sha256').update(verifier).digest()) }
}

/** La dirección que se abre en el navegador para que la persona autorice a Colmena. */
export function authUrl(client: GoogleClient, redirectUri: string, challenge: string, state: string): string {
  const params = new URLSearchParams({
    client_id: client.id,
    redirect_uri: redirectUri,
    response_type: 'code',
    scope: SCOPES,
    code_challenge: challenge,
    code_challenge_method: 'S256',
    state,
    // Sin esto Google no da el permiso que dura, y habría que autorizar cada hora.
    access_type: 'offline',
    prompt: 'consent'
  })
  return `${AUTH_URL}?${params}`
}

/** El permiso de Google: guarda el que dura y da uno vigente para cada pedido a Calendar. */
export class GoogleAuth {
  private readonly client: GoogleClient
  private readonly store: GoogleAccountStore
  private readonly fetchFn: FetchFn
  private readonly now: () => number
  /** El permiso corto vigente; Google lo da por una hora. */
  private access: { token: string; until: number } | null = null

  constructor(client: GoogleClient, store: GoogleAccountStore, fetchFn: FetchFn = fetch, now: () => number = Date.now) {
    this.client = client
    this.store = store
    this.fetchFn = fetchFn
    this.now = now
  }

  /** La cuenta guardada; `null` si no hay ninguna. */
  account(): Promise<GoogleAccount | null> {
    return this.store.load()
  }

  /** Cambia algo de la cuenta guardada. Sin cuenta, no hace nada. */
  async update(change: Partial<GoogleAccount>): Promise<void> {
    const account = await this.store.load()
    if (account) await this.store.save({ ...account, ...change })
  }

  /** Cambia el código que llegó al autorizar por los permisos, y guarda el que dura con la cuenta. */
  async exchange(code: string, verifier: string, redirectUri: string): Promise<void> {
    const res = await this.token({ grant_type: 'authorization_code', code, code_verifier: verifier, redirect_uri: redirectUri })
    if (typeof res['refresh_token'] !== 'string') throw new Error('Google no devolvió un permiso que dure.')
    const previous = await this.store.load()
    const email = emailFrom(res['id_token'])
    // Volver a conectar la misma cuenta sigue con su calendario; otra cuenta arma el suyo.
    const calendarId = previous && previous.email === email ? previous.calendarId : null
    await this.store.save({ refresh: res['refresh_token'], email, calendarId, syncedAt: null })
    this.remember(res)
  }

  /** Un permiso vigente; si venció, pide otro con el que dura. */
  async accessToken(): Promise<string> {
    if (this.access && this.now() < this.access.until) return this.access.token
    const refresh = (await this.store.load())?.refresh
    if (!refresh) throw new GoogleAuthError('No hay una cuenta de Google conectada.')
    const res = await this.token({ grant_type: 'refresh_token', refresh_token: refresh })
    return this.remember(res)
  }

  /**
   * Desconectar: se le avisa a Google que el permiso ya no sirve y se borra de la PC. Con
   * `leftover`, queda anotado que el calendario `calendarId` no se pudo borrar, para avisarlo en
   * Cuenta y para que volver a conectar la misma cuenta lo siga usando en vez de armar otro.
   */
  async disconnect(leftover?: GoogleAccount['leftover'], calendarId: string | null = null): Promise<void> {
    const account = await this.store.load()
    const refresh = account?.refresh
    this.access = null
    await this.store.save(leftover && account ? { refresh: null, email: account.email, calendarId, syncedAt: null, leftover } : null)
    if (!refresh) return
    // Si no hay conexión, igual queda desconectada en esta PC; el permiso se puede quitar desde la cuenta de Google.
    await this.fetchFn(REVOKE_URL, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams({ token: refresh }).toString()
    }).catch(() => undefined)
  }

  private async token(params: Record<string, string>): Promise<Record<string, unknown>> {
    const res = await this.fetchFn(TOKEN_URL, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams({ client_id: this.client.id, client_secret: this.client.secret, ...params }).toString()
    })
    const body = (await res.json().catch(() => ({}))) as Record<string, unknown>
    if (res.ok) return body
    // invalid_grant: el permiso guardado se revocó o venció.
    if (body['error'] === 'invalid_grant') {
      this.access = null
      // Se borra solo el permiso: la cuenta y su calendario quedan, para "Permiso vencido" y para volver a conectar.
      if (params['grant_type'] === 'refresh_token') await this.update({ refresh: null })
      throw new GoogleAuthError('Google ya no acepta el permiso de Colmena.')
    }
    throw new Error(`Google respondió ${res.status} al pedir el permiso.`)
  }

  private remember(res: Record<string, unknown>): string {
    if (typeof res['access_token'] !== 'string') throw new Error('Google no devolvió un permiso.')
    const seconds = typeof res['expires_in'] === 'number' ? res['expires_in'] : 3600
    // Un minuto antes, para no usarlo justo cuando vence.
    this.access = { token: res['access_token'], until: this.now() + (seconds - 60) * 1000 }
    return this.access.token
  }
}
