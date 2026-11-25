// Google falso para desarrollo: imita lo que Colmena (Rust) usa de Google (autorizar con PKCE, los permisos y
// Google Calendar) en esta PC, para probar Google Calendar sin tocar una cuenta real. Lo abre `npm run dev:rust`.
//
// Autorizar no pide nada: vuelve enseguida a Colmena con el código, como si la persona hubiera tocado "Permitir".
//
// Atajos para probar, con la app abierta:
//   POST /__pruebas/rechazar   prende o apaga: autorizar vuelve con "access_denied", como al tocar "Cancelar"
//   POST /__pruebas/vencer     los permisos guardados dejan de servir, como al quitarle el acceso a Colmena
//   POST /__pruebas/caido      prende o apaga: Calendar responde 503
//   GET  /__pruebas/calendario los calendarios y eventos cargados, para ver qué llegó
import { createHash, randomUUID } from 'node:crypto'
import { createServer } from 'node:http'
import { fileURLToPath } from 'node:url'

export const FAKE_GOOGLE_PORT = Number(process.env.FAKE_GOOGLE_PORT ?? 4011)

/** El cliente de Colmena en el Google falso. No es un cliente de Google real. */
export const FAKE_GOOGLE_CLIENT = { id: 'colmena-pruebas.apps.googleusercontent.com', secret: 'secreto-de-pruebas' }

/** La cuenta de Google que autoriza. Inventada. */
const EMAIL = process.env.FAKE_GOOGLE_EMAIL ?? 'alumno.prueba@example.com'

const SCOPES = ['https://www.googleapis.com/auth/calendar.app.created', 'openid', 'email']

/**
 * Arma un Google falso nuevo, con su propio estado. `startFakeGoogle` lo abre en el puerto; los tests lo abren en
 * uno cualquiera.
 */
export function createFakeGoogle({ email = EMAIL } = {}) {
  /** Códigos de autorización sin usar, con su desafío PKCE y su dirección de vuelta. */
  const codes = new Map()
  const refreshTokens = new Set()
  /** Permisos cortos, con hasta cuándo valen. */
  const accessTokens = new Map()
  /** Calendarios, con sus eventos por id. */
  const calendars = new Map()
  let denying = false
  let down = false

  const json = (res, status, body) => {
    res.statusCode = status
    res.setHeader('Content-Type', 'application/json; charset=utf-8')
    res.end(JSON.stringify(body))
  }

  const readBody = (req) =>
    new Promise((resolve, reject) => {
      const chunks = []
      req.on('data', (chunk) => chunks.push(chunk))
      req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')))
      req.on('error', reject)
    })

  /** Como `id_token`: un JWT sin firma que verificar, con el mail de la cuenta. */
  const idToken = () => {
    const part = (value) => Buffer.from(JSON.stringify(value)).toString('base64url')
    return `${part({ alg: 'none', typ: 'JWT' })}.${part({ email, email_verified: true })}.`
  }

  const newAccessToken = () => {
    const token = `ya29.${randomUUID()}`
    accessTokens.set(token, Date.now() + 3600_000)
    return token
  }

  function authorize(url, res) {
    const p = url.searchParams
    const scope = (p.get('scope') ?? '').split(' ')
    const redirect = p.get('redirect_uri') ?? ''
    // Para apps de escritorio, Google solo vuelve a la propia PC.
    const ok =
      p.get('client_id') === FAKE_GOOGLE_CLIENT.id &&
      p.get('response_type') === 'code' &&
      p.get('code_challenge_method') === 'S256' &&
      Boolean(p.get('code_challenge')) &&
      SCOPES.every((s) => scope.includes(s)) &&
      /^http:\/\/127\.0\.0\.1:\d+(\/.*)?$/.test(redirect)
    if (!ok) {
      res.statusCode = 400
      return res.end('Pedido de autorización inválido')
    }
    const back = new URL(redirect)
    if (p.get('state') !== null) back.searchParams.set('state', p.get('state'))
    if (denying) {
      back.searchParams.set('error', 'access_denied')
    } else {
      const code = `4/${randomUUID()}`
      codes.set(code, { challenge: p.get('code_challenge'), redirect })
      back.searchParams.set('code', code)
    }
    res.statusCode = 302
    res.setHeader('Location', back.toString())
    res.end()
  }

  async function token(req, res) {
    const form = new URLSearchParams(await readBody(req))
    if (form.get('client_id') !== FAKE_GOOGLE_CLIENT.id || form.get('client_secret') !== FAKE_GOOGLE_CLIENT.secret) {
      return json(res, 401, { error: 'invalid_client' })
    }
    if (form.get('grant_type') === 'authorization_code') {
      const pending = codes.get(form.get('code') ?? '')
      codes.delete(form.get('code') ?? '')
      const verifier = form.get('code_verifier') ?? ''
      const challenge = createHash('sha256').update(verifier).digest('base64url')
      if (!pending || pending.challenge !== challenge || pending.redirect !== form.get('redirect_uri')) {
        return json(res, 400, { error: 'invalid_grant' })
      }
      const refresh = `1//${randomUUID()}`
      refreshTokens.add(refresh)
      return json(res, 200, {
        access_token: newAccessToken(),
        expires_in: 3599,
        refresh_token: refresh,
        scope: SCOPES.join(' '),
        token_type: 'Bearer',
        id_token: idToken()
      })
    }
    if (form.get('grant_type') === 'refresh_token') {
      if (!refreshTokens.has(form.get('refresh_token') ?? '')) return json(res, 400, { error: 'invalid_grant' })
      return json(res, 200, { access_token: newAccessToken(), expires_in: 3599, scope: SCOPES.join(' '), token_type: 'Bearer' })
    }
    return json(res, 400, { error: 'unsupported_grant_type' })
  }

  async function revoke(req, res) {
    const form = new URLSearchParams(await readBody(req))
    refreshTokens.delete(form.get('token') ?? '')
    res.end()
  }

  async function calendar(req, res, path) {
    if (down) return json(res, 503, { error: { code: 503, message: 'Backend Error' } })
    const bearer = /^Bearer (.+)$/.exec(req.headers.authorization ?? '')?.[1]
    const until = bearer ? accessTokens.get(bearer) : undefined
    if (!until || until < Date.now()) return json(res, 401, { error: { code: 401, message: 'Invalid Credentials' } })

    const parts = path.split('/').filter(Boolean).map(decodeURIComponent)
    const body = ['POST', 'PUT'].includes(req.method) ? JSON.parse((await readBody(req)) || '{}') : null
    const missing = () => json(res, 404, { error: { code: 404, message: 'Not Found' } })

    // POST /calendars
    if (req.method === 'POST' && parts.length === 1 && parts[0] === 'calendars') {
      const id = `${randomUUID().replaceAll('-', '')}@group.calendar.google.com`
      calendars.set(id, { summary: body.summary, timeZone: body.timeZone, events: new Map() })
      return json(res, 200, { kind: 'calendar#calendar', id, summary: body.summary, timeZone: body.timeZone })
    }
    if (parts[0] !== 'calendars' || parts.length < 2) return missing()
    const cal = calendars.get(parts[1])
    // DELETE /calendars/:id
    if (parts.length === 2 && req.method === 'DELETE') {
      if (!cal) return missing()
      calendars.delete(parts[1])
      res.statusCode = 204
      return res.end()
    }
    if (!cal || parts[2] !== 'events') return missing()
    // POST /calendars/:id/events
    if (parts.length === 3 && req.method === 'POST') {
      // Google acepta ids de 5 a 1024 caracteres, con letras de la a a la v y números.
      if (!/^[a-v0-9]{5,1024}$/.test(body.id ?? '')) return json(res, 400, { error: { code: 400, message: 'Invalid resource id value.' } })
      if (cal.events.has(body.id)) return json(res, 409, { error: { code: 409, message: 'The requested identifier already exists.' } })
      cal.events.set(body.id, body)
      return json(res, 200, { kind: 'calendar#event', ...body })
    }
    const eventId = parts[3]
    if (parts.length !== 4 || !eventId) return missing()
    // PUT /calendars/:id/events/:eventId
    if (req.method === 'PUT') {
      if (!cal.events.has(eventId)) return missing()
      cal.events.set(eventId, { ...body, id: eventId })
      return json(res, 200, { kind: 'calendar#event', ...body, id: eventId })
    }
    // DELETE /calendars/:id/events/:eventId
    if (req.method === 'DELETE') {
      if (!cal.events.has(eventId)) return json(res, 410, { error: { code: 410, message: 'Resource has been deleted' } })
      cal.events.delete(eventId)
      res.statusCode = 204
      return res.end()
    }
    return missing()
  }

  async function handle(req, res) {
    const url = new URL(req.url ?? '/', 'http://127.0.0.1')
    const path = url.pathname
    if (path !== '/__pruebas/calendario') console.log(`${new Date().toISOString()} Google ${req.method} ${path}`)

    if (req.method === 'GET' && path === '/o/oauth2/v2/auth') return authorize(url, res)
    if (req.method === 'POST' && path === '/token') return token(req, res)
    if (req.method === 'POST' && path === '/revoke') return revoke(req, res)
    if (path.startsWith('/calendar/v3/')) return calendar(req, res, path.slice('/calendar/v3'.length))

    if (req.method === 'POST' && path === '/__pruebas/rechazar') {
      denying = !denying
      return res.end(denying ? 'autorizar vuelve rechazado' : 'autorizar vuelve aceptado')
    }
    if (req.method === 'POST' && path === '/__pruebas/vencer') {
      refreshTokens.clear()
      accessTokens.clear()
      return res.end('los permisos dejaron de servir')
    }
    if (req.method === 'POST' && path === '/__pruebas/caido') {
      down = !down
      return res.end(down ? 'Calendar responde 503' : 'Calendar responde')
    }
    if (req.method === 'GET' && path === '/__pruebas/calendario') {
      return json(
        res,
        200,
        [...calendars].map(([id, c]) => ({ id, summary: c.summary, timeZone: c.timeZone, events: [...c.events.values()] }))
      )
    }
    res.statusCode = 404
    res.end()
  }

  return createServer((req, res) => {
    handle(req, res).catch(() => {
      res.statusCode = 500
      res.end()
    })
  })
}

export function startFakeGoogle() {
  const server = createFakeGoogle()
  return new Promise((resolve) => {
    server.listen(FAKE_GOOGLE_PORT, '127.0.0.1', () => {
      console.log(`Google falso en http://127.0.0.1:${FAKE_GOOGLE_PORT} (cuenta: ${EMAIL})`)
      resolve(server)
    })
  })
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  await startFakeGoogle()
}
