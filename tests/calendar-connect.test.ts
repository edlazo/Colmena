import { createHash } from 'node:crypto'
import { describe, expect, it } from 'vitest'
import { CalendarService } from '../src/core/calendar/calendar-service'
import { authUrl, GoogleAuth, GoogleAuthError, parseAccount, pkce, SCOPES, type GoogleAccount, type GoogleAccountStore } from '../src/core/calendar/google-auth'
import { GoogleError } from '../src/core/calendar/google-calendar'
import type { CalendarState } from '../src/shared/calendar'

const CLIENT = { id: 'cliente.apps.googleusercontent.com', secret: 'secreto-de-prueba' }
const EMAIL = 'lucia.fernandez@ejemplo.com'
const CONNECTED: GoogleAccount = { refresh: 'largo', email: EMAIL, calendarId: 'cal1', syncedAt: '2026-10-21T18:02:00.000Z' }

class MemoryAccount implements GoogleAccountStore {
  account: GoogleAccount | null
  constructor(account: GoogleAccount | null = null) {
    this.account = account
  }
  load = async () => this.account
  save = async (account: GoogleAccount | null) => void (this.account = account)
}

/** El `id_token` que da Google con `openid email`: solo importa la parte del medio. */
const idToken = (email: string) => `cabecera.${Buffer.from(JSON.stringify({ email })).toString('base64url')}.firma`

/** El servidor de permisos de Google, de mentira: responde lo que se le cargue y anota cada pedido. */
function fakeTokenServer(...answers: { status: number; body: Record<string, unknown> }[]) {
  const asked: { url: string; params: URLSearchParams }[] = []
  const fetchFn = async (url: string, init: { body: string }) => {
    asked.push({ url, params: new URLSearchParams(init.body) })
    const answer = answers.shift() ?? { status: 200, body: {} }
    return { ok: answer.status < 400, status: answer.status, json: async () => answer.body }
  }
  return { asked, fetchFn }
}

describe('autorizar con Google', () => {
  it('PKCE: el challenge es el SHA-256 del verifier, en base64url', () => {
    const { verifier, challenge } = pkce(() => Buffer.alloc(48, 7))
    expect(challenge).toBe(createHash('sha256').update(verifier).digest('base64url'))
    expect(verifier).toMatch(/^[A-Za-z0-9_-]{64}$/)
  })

  it('la dirección pide el permiso de su calendario y el mail de la cuenta, con PKCE y un permiso que dure', () => {
    const url = new URL(authUrl(CLIENT, 'http://127.0.0.1:5555', 'reto', 'estado'))
    expect(url.origin + url.pathname).toBe('https://accounts.google.com/o/oauth2/v2/auth')
    expect(Object.fromEntries(url.searchParams)).toEqual({
      client_id: CLIENT.id,
      redirect_uri: 'http://127.0.0.1:5555',
      response_type: 'code',
      scope: 'https://www.googleapis.com/auth/calendar.app.created openid email',
      code_challenge: 'reto',
      code_challenge_method: 'S256',
      state: 'estado',
      access_type: 'offline',
      prompt: 'consent'
    })
    expect(SCOPES).toContain('openid email')
  })

  it('guarda el permiso que dura con el mail de la cuenta, y reusa el corto hasta un minuto antes de que venza', async () => {
    const store = new MemoryAccount()
    let now = 0
    const server = fakeTokenServer(
      { status: 200, body: { access_token: 'corto-1', expires_in: 3600, refresh_token: 'largo', id_token: idToken(EMAIL) } },
      { status: 200, body: { access_token: 'corto-2', expires_in: 3600 } }
    )
    const auth = new GoogleAuth(CLIENT, store, server.fetchFn, () => now)

    await auth.exchange('codigo', 'verificador', 'http://127.0.0.1:5555')
    expect(store.account).toEqual({ refresh: 'largo', email: EMAIL, calendarId: null, syncedAt: null })
    expect(Object.fromEntries(server.asked[0]!.params)).toMatchObject({ grant_type: 'authorization_code', code: 'codigo', code_verifier: 'verificador' })

    expect(await auth.accessToken()).toBe('corto-1')
    now = 3540_000
    expect(await auth.accessToken()).toBe('corto-2')
    expect(Object.fromEntries(server.asked[1]!.params)).toMatchObject({ grant_type: 'refresh_token', refresh_token: 'largo' })
  })

  it('volver a conectar la misma cuenta sigue con su calendario; otra cuenta arma el suyo', async () => {
    const answer = (email: string) => ({ status: 200, body: { access_token: 'corto', refresh_token: 'nuevo', id_token: idToken(email) } })
    const misma = new MemoryAccount({ ...CONNECTED, refresh: null })
    await new GoogleAuth(CLIENT, misma, fakeTokenServer(answer(EMAIL)).fetchFn).exchange('c', 'v', 'http://127.0.0.1:1')
    expect(misma.account).toMatchObject({ refresh: 'nuevo', calendarId: 'cal1' })

    const otra = new MemoryAccount({ ...CONNECTED, refresh: null })
    await new GoogleAuth(CLIENT, otra, fakeTokenServer(answer('otra@ejemplo.com')).fetchFn).exchange('c', 'v', 'http://127.0.0.1:1')
    expect(otra.account).toMatchObject({ email: 'otra@ejemplo.com', calendarId: null })
  })

  it('volver a conectar la misma cuenta después de que el calendario quedó en Google sigue con ese calendario', async () => {
    const store = new MemoryAccount({ refresh: null, email: EMAIL, calendarId: 'cal1', syncedAt: null, leftover: 'offline' })
    const server = fakeTokenServer({ status: 200, body: { access_token: 'corto', refresh_token: 'nuevo', id_token: idToken(EMAIL) } })
    await new GoogleAuth(CLIENT, store, server.fetchFn).exchange('c', 'v', 'http://127.0.0.1:1')
    expect(store.account).toEqual({ refresh: 'nuevo', email: EMAIL, calendarId: 'cal1', syncedAt: null })
  })

  it('si Google ya no acepta el permiso, borra solo el permiso: la cuenta y su calendario quedan', async () => {
    const store = new MemoryAccount(CONNECTED)
    const auth = new GoogleAuth(CLIENT, store, fakeTokenServer({ status: 400, body: { error: 'invalid_grant' } }).fetchFn)

    await expect(auth.accessToken()).rejects.toBeInstanceOf(GoogleAuthError)
    expect(store.account).toEqual({ ...CONNECTED, refresh: null })
  })

  it('desconectar avisa a Google y borra la cuenta de la PC, aunque Google no conteste', async () => {
    const store = new MemoryAccount(CONNECTED)
    const asked: string[] = []
    const auth = new GoogleAuth(CLIENT, store, async (url) => {
      asked.push(url)
      throw new Error('sin conexión')
    })

    await auth.disconnect()

    expect(asked).toEqual(['https://oauth2.googleapis.com/revoke'])
    expect(store.account).toBeNull()
  })

  it('lo guardado que no se entiende cuenta como nada', () => {
    expect(parseAccount(JSON.stringify(CONNECTED))).toEqual(CONNECTED)
    expect(parseAccount('un-permiso-de-una-version-de-prueba')).toBeNull()
    expect(parseAccount(null)).toBeNull()
  })
})

describe('la conexión desde Cuenta', () => {
  function service(options: { account?: GoogleAccount; login?: (signal: AbortSignal) => Promise<void>; run?: () => Promise<void>; remove?: () => Promise<void> } = {}) {
    const store = new MemoryAccount(options.account ?? null)
    const calls: string[] = []
    const calendar = new CalendarService({
      auth: new GoogleAuth(CLIENT, store, fakeTokenServer().fetchFn),
      sync: {
        run: options.run ?? (async () => void calls.push('sincronizar')),
        count: () => 4,
        forget: async () => void calls.push('olvidar'),
        remove: options.remove ?? (async () => void calls.push('borrar calendario'))
      },
      login: options.login ?? (async () => void (store.account = { refresh: 'largo', email: EMAIL, calendarId: null, syncedAt: null })),
      now: () => new Date('2026-10-21T18:30:00Z')
    })
    const states: CalendarState['status'][] = []
    calendar.onChange((s) => states.push(s.status))
    return { calendar, calls, states, store }
  }

  it('sin el cliente de Google no se puede conectar', () => {
    const sync = { run: async () => {}, count: () => 0, forget: async () => {}, remove: async () => {} }
    const calendar = new CalendarService({ auth: null, sync, login: async () => {} })
    expect(calendar.getState()).toEqual({ status: 'unavailable' })
  })

  it('conectar: espera la autorización, sincroniza enseguida y guarda cuándo', async () => {
    const { calendar, calls, states, store } = service()

    await calendar.connect()

    expect(states).toEqual(['connecting', 'connected', 'connected'])
    expect(calls).toEqual(['olvidar', 'sincronizar'])
    expect(calendar.getState()).toEqual({ status: 'connected', email: EMAIL, eventos: 4, syncedAt: '2026-10-21T18:30:00.000Z', error: null })
    expect(store.account?.syncedAt).toBe('2026-10-21T18:30:00.000Z')
  })

  it('cancelar mientras se espera deja todo como estaba', async () => {
    const { calendar } = service({
      login: (signal) => new Promise((_resolve, reject) => signal.addEventListener('abort', () => reject(new Error('cancelado'))))
    })

    const connecting = calendar.connect()
    calendar.cancel()
    await connecting

    expect(calendar.getState()).toEqual({ status: 'disconnected' })
  })

  it('al abrir la app sigue como quedó: conectada, con el permiso vencido o con el calendario sin borrar', async () => {
    const conectada = service({ account: CONNECTED })
    await conectada.calendar.start()
    expect(conectada.calendar.getState()).toMatchObject({ status: 'connected', email: EMAIL })

    const vencida = service({ account: { ...CONNECTED, refresh: null } })
    await vencida.calendar.start()
    expect(vencida.calendar.getState()).toEqual({ status: 'expired', email: EMAIL, syncedAt: CONNECTED.syncedAt })

    const quedo = service({ account: { refresh: null, email: EMAIL, calendarId: null, syncedAt: null, leftover: 'offline' } })
    await quedo.calendar.start()
    expect(quedo.calendar.getState()).toEqual({ status: 'leftover', reason: 'offline' })
  })

  it('un permiso que Google ya no acepta pide volver a conectar; otro error, reintentar después', async () => {
    const vencido = service({ account: CONNECTED, run: async () => Promise.reject(new GoogleError(401, 'vencido')) })
    await vencido.calendar.start()
    await vencido.calendar.syncNow()
    expect(vencido.calendar.getState()).toEqual({ status: 'expired', email: EMAIL, syncedAt: CONNECTED.syncedAt })

    const caido = service({ account: CONNECTED, run: async () => Promise.reject(new GoogleError(500, 'caído')) })
    await caido.calendar.start()
    await caido.calendar.syncNow()
    expect(caido.calendar.getState()).toMatchObject({ status: 'connected', error: expect.stringMatching(/próxima vuelta/) })
  })

  it('pedir sincronizar mientras corre otra no las pisa: hace una más al terminar', async () => {
    let runs = 0
    let release: () => void = () => {}
    const { calendar } = service({
      account: CONNECTED,
      run: () => {
        runs++
        return runs === 1 ? new Promise<void>((resolve) => (release = resolve)) : Promise.resolve()
      }
    })
    await calendar.start()
    const second = calendar.syncNow()
    const third = calendar.syncNow()
    release()
    await Promise.all([second, third])

    expect(runs).toBe(2)
  })

  it('desconectar con otra sincronización pedida no la deja arrancar en el medio', async () => {
    let runs = 0
    let release: () => void = () => {}
    const { calendar, calls } = service({
      account: CONNECTED,
      run: () => {
        runs++
        return runs === 1 ? new Promise<void>((resolve) => (release = resolve)) : Promise.resolve()
      }
    })
    await calendar.start()
    const pending = calendar.syncNow()
    const disconnecting = calendar.disconnect()
    release()
    await Promise.all([pending, disconnecting])

    expect(runs).toBe(1)
    expect(calls).toEqual(['borrar calendario'])
    expect(calendar.getState()).toEqual({ status: 'disconnected' })
  })

  it('desconectar borra el calendario de Google y la cuenta de la PC', async () => {
    const { calendar, calls, store } = service({ account: CONNECTED })
    await calendar.start()

    await calendar.disconnect()

    expect(calendar.getState()).toEqual({ status: 'disconnected' })
    expect(calls).toContain('borrar calendario')
    expect(store.account).toBeNull()
  })

  it('sin internet al desconectar, avisa que el calendario quedó en Google, también después de reiniciar', async () => {
    const { calendar, store } = service({ account: CONNECTED, remove: async () => Promise.reject(new TypeError('fetch failed')) })
    await calendar.start()

    await calendar.disconnect()

    expect(calendar.getState()).toEqual({ status: 'leftover', reason: 'offline' })
    // El id queda: si se vuelve a conectar la misma cuenta, sigue con ese calendario y no arma otro.
    expect(store.account).toMatchObject({ refresh: null, calendarId: 'cal1', leftover: 'offline' })

    await calendar.dismiss()
    expect(calendar.getState()).toEqual({ status: 'disconnected' })
    expect(store.account).toBeNull()
  })

  it('con el permiso vencido el calendario no se puede borrar: también lo avisa', async () => {
    const { calendar } = service({ account: { ...CONNECTED, refresh: null }, remove: async () => Promise.reject(new GoogleAuthError('vencido')) })
    await calendar.start()

    await calendar.disconnect()

    expect(calendar.getState()).toEqual({ status: 'leftover', reason: 'expired' })
  })
})
