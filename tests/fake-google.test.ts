import { createHash } from 'node:crypto'
import type { Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { createFakeGoogle, FAKE_GOOGLE_CLIENT } from '../scripts/fake-google.mjs'

let server: Server
let base: string

beforeEach(async () => {
  server = createFakeGoogle({ email: 'prueba@example.com' }) as Server
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
})

afterEach(() => {
  server.close()
})

const verifier = 'v'.repeat(64)
const challenge = createHash('sha256').update(verifier).digest('base64url')
const redirect = 'http://127.0.0.1:53682'

function authUrl(changes: Record<string, string> = {}): string {
  const params = new URLSearchParams({
    client_id: FAKE_GOOGLE_CLIENT.id,
    redirect_uri: redirect,
    response_type: 'code',
    scope: 'https://www.googleapis.com/auth/calendar.app.created openid email',
    code_challenge: challenge,
    code_challenge_method: 'S256',
    state: 'abc',
    access_type: 'offline',
    prompt: 'consent',
    ...changes
  })
  return `${base}/o/oauth2/v2/auth?${params}`
}

const post = (path: string, form: Record<string, string>) =>
  fetch(`${base}${path}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams(form).toString()
  })

const client = { client_id: FAKE_GOOGLE_CLIENT.id, client_secret: FAKE_GOOGLE_CLIENT.secret }

type Tokens = { access_token: string; refresh_token: string; id_token: string }

/** Autoriza y cambia el código por los permisos. */
async function connect(): Promise<Tokens> {
  const back = new URL((await fetch(authUrl(), { redirect: 'manual' })).headers.get('location')!)
  const res = await post('/token', { ...client, grant_type: 'authorization_code', code: back.searchParams.get('code')!, code_verifier: verifier, redirect_uri: redirect })
  return (await res.json()) as Tokens
}

const calendar = (token: string, method: string, path: string, body?: unknown) =>
  fetch(`${base}/calendar/v3${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body)
  })

describe('Google falso: autorizar', () => {
  it('vuelve enseguida a la PC con el código y el mismo state', async () => {
    const res = await fetch(authUrl(), { redirect: 'manual' })

    expect(res.status).toBe(302)
    const back = new URL(res.headers.get('location')!)
    expect(back.origin).toBe(redirect)
    expect(back.searchParams.get('state')).toBe('abc')
    expect(back.searchParams.get('code')).toBeTruthy()
  })

  it('rechaza otro cliente, una vuelta que no es a la PC o un pedido sin PKCE', async () => {
    const malos: Record<string, string>[] = [{ client_id: 'otro' }, { redirect_uri: 'https://example.com' }, { code_challenge_method: 'plain' }]
    for (const changes of malos) {
      expect((await fetch(authUrl(changes), { redirect: 'manual' })).status).toBe(400)
    }
  })

  it('con /__pruebas/rechazar vuelve con access_denied, como al tocar Cancelar', async () => {
    await fetch(`${base}/__pruebas/rechazar`, { method: 'POST' })

    const back = new URL((await fetch(authUrl(), { redirect: 'manual' })).headers.get('location')!)

    expect(back.searchParams.get('error')).toBe('access_denied')
    expect(back.searchParams.get('code')).toBeNull()
  })
})

describe('Google falso: permisos', () => {
  it('cambia el código por los permisos solo con el verificador PKCE, una sola vez, y da el mail en id_token', async () => {
    const back = new URL((await fetch(authUrl(), { redirect: 'manual' })).headers.get('location')!)
    const code = back.searchParams.get('code')!
    const wrong = await post('/token', { ...client, grant_type: 'authorization_code', code, code_verifier: 'otro', redirect_uri: redirect })
    expect(await wrong.json()).toEqual({ error: 'invalid_grant' })

    const back2 = new URL((await fetch(authUrl(), { redirect: 'manual' })).headers.get('location')!)
    const form = { ...client, grant_type: 'authorization_code', code: back2.searchParams.get('code')!, code_verifier: verifier, redirect_uri: redirect }
    const tokens = (await (await post('/token', form)).json()) as Tokens
    expect(tokens).toMatchObject({ token_type: 'Bearer', expires_in: 3599 })
    expect(JSON.parse(Buffer.from(tokens.id_token.split('.')[1] ?? '', 'base64url').toString())).toMatchObject({ email: 'prueba@example.com' })
    expect((await post('/token', form)).status).toBe(400)
  })

  it('renueva con el permiso que dura hasta que se revoca o se vence', async () => {
    const { refresh_token } = await connect()
    const refresh = () => post('/token', { ...client, grant_type: 'refresh_token', refresh_token })

    expect((await refresh()).status).toBe(200)
    await post('/revoke', { token: refresh_token })
    expect(await (await refresh()).json()).toEqual({ error: 'invalid_grant' })

    const other = await connect()
    await fetch(`${base}/__pruebas/vencer`, { method: 'POST' })
    expect((await post('/token', { ...client, grant_type: 'refresh_token', refresh_token: other.refresh_token })).status).toBe(400)
  })
})

describe('Google falso: Calendar', () => {
  it('crea el calendario y sus eventos, con 409 si el id ya está y 404 o 410 si no está', async () => {
    const { access_token } = await connect()
    const creado = await calendar(access_token, 'POST', '/calendars', { summary: 'Colmena', timeZone: 'America/Argentina/Buenos_Aires' })
    const { id } = (await creado.json()) as { id: string }
    const events = `/calendars/${encodeURIComponent(id)}/events`
    const evento = { summary: 'TP 1', status: 'confirmed' }

    expect((await calendar(access_token, 'POST', events, { ...evento, id: 'colmena7' })).status).toBe(200)
    expect((await calendar(access_token, 'POST', events, { ...evento, id: 'colmena7' })).status).toBe(409)
    expect((await calendar(access_token, 'POST', events, { ...evento, id: 'Colmena-7' })).status).toBe(400)
    expect((await calendar(access_token, 'PUT', `${events}/colmena7`, { ...evento, summary: 'TP 1 (cambió)' })).status).toBe(200)
    expect((await calendar(access_token, 'PUT', `${events}/colmena8`, evento)).status).toBe(404)
    const cargado = await (await fetch(`${base}/__pruebas/calendario`)).json()
    expect(cargado).toEqual([
      { id, summary: 'Colmena', timeZone: 'America/Argentina/Buenos_Aires', events: [{ ...evento, summary: 'TP 1 (cambió)', id: 'colmena7' }] }
    ])

    expect((await calendar(access_token, 'DELETE', `${events}/colmena7`)).status).toBe(204)
    expect((await calendar(access_token, 'DELETE', `${events}/colmena7`)).status).toBe(410)
    expect((await calendar(access_token, 'DELETE', `/calendars/${encodeURIComponent(id)}`)).status).toBe(204)
    expect((await calendar(access_token, 'POST', events, { ...evento, id: 'colmena9' })).status).toBe(404)
  })

  it('sin un permiso vigente responde 401, y con /__pruebas/caido responde 503', async () => {
    expect((await calendar('inventado', 'POST', '/calendars', { summary: 'Colmena' })).status).toBe(401)

    const { access_token } = await connect()
    await fetch(`${base}/__pruebas/caido`, { method: 'POST' })
    expect((await calendar(access_token, 'POST', '/calendars', { summary: 'Colmena' })).status).toBe(503)
  })
})
