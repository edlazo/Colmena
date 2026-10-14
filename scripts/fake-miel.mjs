// MIeL falso para desarrollo: imita el inicio de sesión y las páginas internas del sitio real en esta PC.
// Uso: `npm run fake-miel` y abrir la app con MIEL_BASE_URL=http://127.0.0.1:4010 (o `npm run dev:fake`).
import { randomUUID } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { fileURLToPath } from 'node:url'

export const FAKE_PORT = Number(process.env.FAKE_MIEL_PORT ?? 4010)

// Cuentas de prueba. No son credenciales reales de nadie.
const USUARIO = process.env.FAKE_MIEL_USUARIO ?? 'alumno.prueba'
const CLAVE = process.env.FAKE_MIEL_CLAVE ?? 'clave-de-prueba'
const USUARIO_BLOQUEADO = 'alumno.bloqueado'

/** Páginas internas. Salen de `fixtures/miel/`, que tiene la estructura de MIeL con datos inventados. */
const PAGES = [
  [/^\/principal\/interno\/$/, 'interno'],
  [/^\/mensajeria\/entrada\/comision\/(\d+)$/, 'mensajes'],
  [/^\/forov2\/temas\/comision\/(\d+)$/, 'foro'],
  [/^\/portafolio\/practicas\/comision\/(\d+)$/, 'practicas'],
  [/^\/calendario\/calendario\/$/, 'calendario']
]

/** Lo que se ve sin sesión iniciada: la página con el formulario de ingreso. */
const LOGIN_PAGE =
  '<!doctype html><title>MIeL falso</title><main><h1>MIeL falso para desarrollo</h1><form id="formLogin"></form></main>'

async function internalPage(name, comision) {
  const html = await readFile(new URL(`../fixtures/miel/${name}.html`, import.meta.url), 'utf8')
  if (!comision || comision === '1001') return html
  // Las páginas de prueba son de la comisión 1001: se adaptan a la pedida para que
  // los números de mensajes, temas y prácticas no se repitan entre comisiones.
  return html
    .replaceAll('/comision/1001', `/comision/${comision}`)
    .replace(/\/(id|tema)\/([1-9]\d*)/g, (_match, kind, id) => `/${kind}/${comision}${id}`)
    .replace(/data-id="(\d+)"/g, (_match, id) => `data-id="${comision}${id}"`)
}

/** Sesiones con login hecho, por valor de la cookie PHPSESSID. */
const logged = new Set()

/** Con el modo mantenimiento prendido, todo responde 503: sirve para ver saltar el freno de emergencia. */
let maintenance = false

function sessionId(req) {
  const match = /(?:^|;\s*)PHPSESSID=([^;]+)/.exec(req.headers.cookie ?? '')
  return match?.[1] ?? null
}

async function readForm(req) {
  let body = ''
  for await (const chunk of req) body += chunk
  return new URLSearchParams(body)
}

async function handle(req, res) {
  const { pathname } = new URL(req.url, 'http://localhost')
  let sid = sessionId(req)
  if (!sid) {
    sid = randomUUID()
    res.setHeader('Set-Cookie', `PHPSESSID=${sid}; Path=/; HttpOnly`)
  }
  // Se registra la ruta, nunca el cuerpo: ahí viaja la contraseña.
  console.log(`${new Date().toISOString()} ${req.method} ${pathname}`)

  if (req.method === 'POST' && pathname === '/__pruebas/mantenimiento') {
    maintenance = !maintenance
    return res.end(maintenance ? 'mantenimiento prendido' : 'mantenimiento apagado')
  }
  if (maintenance) {
    res.statusCode = 503
    return res.end('MIeL en mantenimiento')
  }

  if (req.method === 'POST' && pathname === '/principal/event/login/') {
    const form = await readForm(req)
    let estado = 1
    if (form.get('usuario') === USUARIO_BLOQUEADO) estado = 3
    else if (form.get('usuario') === USUARIO && form.get('clave') === CLAVE) estado = 0
    if (estado === 0) logged.add(sid)
    res.setHeader('Content-Type', 'application/json')
    return res.end(JSON.stringify({ estado }))
  }

  if (req.method === 'GET' && pathname === '/principal/event/isLogged/') {
    return res.end(logged.has(sid) ? '1' : '0')
  }

  // Simula el vencimiento de la sesión de un día para el otro.
  if (req.method === 'POST' && pathname === '/__pruebas/vencer-sesiones') {
    logged.clear()
    return res.end('ok')
  }

  res.setHeader('Content-Type', 'text/html; charset=UTF-8')
  for (const [pattern, name] of PAGES) {
    const match = pattern.exec(pathname)
    if (req.method === 'GET' && match && logged.has(sid)) return res.end(await internalPage(name, match[1]))
  }
  res.end(LOGIN_PAGE)
}

export function startFakeMiel() {
  const server = createServer((req, res) => {
    handle(req, res).catch(() => {
      res.statusCode = 500
      res.end()
    })
  })
  return new Promise((resolve) => {
    server.listen(FAKE_PORT, '127.0.0.1', () => {
      console.log(`MIeL falso en http://127.0.0.1:${FAKE_PORT} (usuario de prueba: ${USUARIO})`)
      resolve(server)
    })
  })
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  await startFakeMiel()
}
