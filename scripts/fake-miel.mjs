// MIeL falso para desarrollo: imita el inicio de sesión y las páginas internas del sitio real en esta PC.
// Uso: `npm run fake-miel` y abrir la app con MIEL_BASE_URL=http://127.0.0.1:4010 (o `npm run dev:fake`).
//
// Atajos para probar, con la app abierta:
//   POST /__pruebas/mensaje-nuevo    llega un mensaje sin leer a la primera materia (1001)
//   POST /__pruebas/correccion-nueva la primera práctica de 1001 figura entregada y corregida
//   POST /__pruebas/mantenimiento    todo responde 503, para ver saltar el freno de emergencia
//   POST /__pruebas/vencer-sesiones  la sesión vence, como de un día para el otro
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
  [/^\/mensajeria\/verEntrada\/comision\/(\d+)\/pag\/1\/from\/entrada\/id\/(\d+)$/, 'mensaje'],
  [/^\/forov2\/temas\/comision\/(\d+)$/, 'foro'],
  [/^\/forov2\/mensajes\/comision\/(\d+)\/tema\/(\d+)$/, 'tema'],
  [/^\/portafolio\/practicas\/comision\/(\d+)$/, 'practicas'],
  [/^\/portafolio\/entregas\/comision\/(\d+)\/id\/(\d+)$/, 'practica'],
  [/^\/calendario\/calendario\/$/, 'calendario']
]

/** Lo que se ve sin sesión iniciada: la página con el formulario de ingreso. */
const LOGIN_PAGE =
  '<!doctype html><title>MIeL falso</title><main><h1>MIeL falso para desarrollo</h1><form id="formLogin"></form></main>'

/** Mensajes que llegaron con `/__pruebas/mensaje-nuevo`, todos en la comisión 1001. */
const newMessages = []
const readMessages = new Set()
/** Con `/__pruebas/correccion-nueva`, la práctica 90001 aparece entregada y corregida. */
let corrected = false

async function internalPage(name, comision, item) {
  let html = await readFile(new URL(`../fixtures/miel/${name}.html`, import.meta.url), 'utf8')

  if (name === 'interno') html = withUnreadBadge(html)
  if (name === 'practicas' && comision === '1001' && corrected) {
    // La primera práctica figura entregada y corregida, con las fechas del detalle de prueba.
    html = html.replace(
      /(\[ENTREGAR \/ VER\]\s*<\/a>\s*<\/td>\s*<td[^>]*>)---(<\/td>\s*<td[^>]*>)---/,
      (_match, before, between) => `${before}03/10/2026 21:05:40${between}06/10/2026 18:30:00`
    )
  }
  if (name === 'mensajes' && comision === '1001') html = withNewMessages(html)
  if (name === 'mensaje') {
    // La página de prueba es la del mensaje 70002: se adapta al mensaje pedido.
    if (newMessages.includes(item)) readMessages.add(item)
    html = html.replace('value="70002"', `value="${item}"`)
  }
  if (name === 'tema') {
    // Las publicaciones llevan el número del tema delante, para que no se repitan entre temas.
    html = html
      .replace(/idMensaje-(\d+)/g, (_match, id) => `idMensaje-${item}${id}`)
      .replace(/data-idMensajePadre="(\d+)"/g, (_match, id) => `data-idMensajePadre="${item}${id}"`)
  }

  if (!comision || comision === '1001') return html
  // Las páginas de prueba son de la comisión 1001: se adaptan a la pedida para que
  // los números de mensajes, temas y prácticas no se repitan entre comisiones.
  return html
    .replaceAll('/comision/1001', `/comision/${comision}`)
    .replace(/\/(id|tema)\/([1-9]\d*)/g, (_match, kind, id) => `/${kind}/${comision}${id}`)
    .replace(/data-id="(\d+)"/g, (_match, id) => `data-id="${comision}${id}"`)
}

/** Contador de mensajes sin leer de la comisión 1001 en la página principal. */
function withUnreadBadge(html) {
  const unread = newMessages.filter((id) => !readMessages.has(id)).length
  if (unread === 0) return html
  return html.replace(
    '<div class="w3-small">Mensajes</div>',
    `<div class="w3-small">Mensajes</div>\n<span class="w3-badge w3-red w3-small">${unread}</span>`
  )
}

/** Filas de los mensajes nuevos arriba de la bandeja de la comisión 1001, igual que en MIeL. */
function withNewMessages(html) {
  const rows = [...newMessages].reverse().map((id) => {
    const read = readMessages.has(id)
    return `<tr class="${read ? 'mensaje-leido' : 'mensaje-no-leido'}">
                <td>${new Date().toLocaleDateString('es-AR', { day: '2-digit', month: '2-digit', year: 'numeric' })}</td>
                <td>Docente, Ana</td>
                <td class="w3-right-align"></td>
                <td><a class="verMensaje" href="https://miel.unlam.edu.ar/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/${id}">Mensaje de prueba ${id}</a></td>
                <td class="w3-right-align"><a href="javascript:void(0);" class="botonLeido" data-id="${id}" data-practica="0" data-estado="${read ? 1 : 0}"></a></td>
                <td class="w3-hide-small"><span class=""></span></td>
            </tr>`
  })
  return html.replace('<tr class="mensaje-leido">', `${rows.join('\n')}\n<tr class="mensaje-leido">`)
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

  if (req.method === 'POST' && pathname === '/__pruebas/correccion-nueva') {
    corrected = true
    return res.end('la práctica 90001 figura corregida')
  }

  if (req.method === 'POST' && pathname === '/__pruebas/mensaje-nuevo') {
    const id = String(79001 + newMessages.length)
    newMessages.push(id)
    return res.end(`llegó el mensaje ${id}`)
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
    if (req.method === 'GET' && match && logged.has(sid)) return res.end(await internalPage(name, match[1], match[2]))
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
