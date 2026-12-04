// MIeL falso para desarrollo: imita el inicio de sesión y las páginas internas del sitio real en esta PC.
// Uso: `npm run fake-miel` y abrir la app con MIEL_BASE_URL=http://127.0.0.1:4010 (o `npm run dev:fake`).
//
// Atajos para probar, con la app abierta:
//   POST /__pruebas/mensaje-nuevo    llega un mensaje sin leer a la primera materia (1001)
//   POST /__pruebas/correccion-nueva la primera práctica de 1001 figura entregada y corregida
//   POST /__pruebas/mantenimiento    todo responde 503, para ver saltar el freno de emergencia
//   POST /__pruebas/vencer-sesiones  la sesión vence, como de un día para el otro
//   POST /__pruebas/entregas-mudas   prende o apaga: la próxima entrega se guarda pero MIeL no responde
//   POST /__pruebas/entregas-tardias prende o apaga: la próxima entrega figura en MIeL recién a los 2 minutos
//   POST /__pruebas/material-roto    prende o apaga: los archivos del material responden 404
//   POST /__pruebas/mensajes-mudos   prende o apaga: el próximo mensaje se guarda pero MIeL no responde
//   POST /__pruebas/mensajes-perdidos prende o apaga: los mensajes se responden bien pero no se guardan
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
  [/^\/mensajeria\/redactar\/comision\/(\d+)$/, 'redactar'],
  [/^\/mensajeria\/salida\/comision\/(\d+)$/, 'enviados'],
  [/^\/mensajeria\/verSalida\/comision\/(\d+)\/pag\/1\/from\/salida\/id\/(\d+)$/, 'enviado'],
  [/^\/forov2\/temas\/comision\/(\d+)$/, 'foro'],
  [/^\/forov2\/mensajes\/comision\/(\d+)\/tema\/(\d+)$/, 'tema'],
  [/^\/portafolio\/practicas\/comision\/(\d+)$/, 'practicas'],
  [/^\/portafolio\/entregas\/comision\/(\d+)\/id\/(\d+)$/, 'practica'],
  [/^\/calendario\/calendario\/$/, 'calendario'],
  [/^\/contenido\/archivos\/comision\/(\d+)$/, 'archivos']
]

/** Lo que se ve sin sesión iniciada: la página con el formulario de ingreso. */
const LOGIN_PAGE =
  '<!doctype html><title>MIeL falso</title><main><h1>MIeL falso para desarrollo</h1><form id="formLogin"></form></main>'

/** Mensajes que llegaron con `/__pruebas/mensaje-nuevo`, todos en la comisión 1001. */
const newMessages = []
const readMessages = new Set()
/** Con `/__pruebas/correccion-nueva`, la práctica 90001 aparece entregada y corregida. */
let corrected = false

/** Entregas recibidas, por `comisión/práctica`, de la más vieja a la más nueva. */
const deliveries = new Map()
/** Con `/__pruebas/entregas-mudas`, una entrega se guarda pero nunca se responde. Junto con `entregas-tardias`, se ve "No pude confirmar". */
let muteDeliveries = false
/** Con `/__pruebas/entregas-tardias`, una entrega figura recién a los 2 minutos: la comprobación no la encuentra. */
let lateDeliveries = false
const LATE_MS = 2 * 60_000
/** Mensajes mandados desde la app (respuestas y nuevos), del más viejo al más nuevo. */
const sentMessages = []
/** Con `/__pruebas/mensajes-mudos`, un mensaje se guarda pero nunca se responde: la app tiene que buscarlo en enviados. */
let muteMessages = false
/** Con `/__pruebas/mensajes-perdidos`, MIeL responde bien pero el mensaje no aparece en enviados: queda sin confirmar. */
let lostMessages = false
/** Los docentes de Redactar y de la respuesta de prueba, por `tipo[]` y número (sin el número de comisión delante). */
const TEACHERS = { 'tutores[]': { 0: 'Todos los tutores' }, 'tutor[]': { 501: 'Docente, Ana', 502: 'AYUDANTE, BRUNO' } }
/** Con `/__pruebas/material-roto`, los archivos del material no se pueden bajar. */
let brokenMaterial = false

/** Imagen de prueba de 1×1 píxel. */
const TEST_PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
  'base64'
)

/** Un PDF de una página con el nombre del archivo, que cualquier visor abre. */
function testPdf(name) {
  const text = `Material de prueba: ${name}`.normalize('NFD').replace(/[^\x20-\x7e]|[()\\]/g, '')
  const stream = `BT /F1 16 Tf 72 720 Td (${text}) Tj ET`
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
    `<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>'
  ]
  let pdf = '%PDF-1.4\n'
  const offsets = objects.map((body, i) => {
    const offset = pdf.length
    pdf += `${i + 1} 0 obj\n${body}\nendobj\n`
    return offset
  })
  const xref = pdf.length
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`
  pdf += offsets.map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`).join('')
  pdf += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`
  return Buffer.from(pdf, 'latin1')
}

/** Las entregas de una práctica que ya figuran en MIeL. */
function visibleDeliveries(key) {
  return (deliveries.get(key) ?? []).filter((d) => d.visible <= Date.now())
}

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
  if (name === 'practica') {
    // La página de prueba es la de la práctica 90001: el formulario lleva el número pedido.
    html = html.replace('id="codPractica" name="codPractica" value="90001"', `id="codPractica" name="codPractica" value="${item}"`)
    html = withDeliveries(html, comision, item)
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

const escapeHtml = (value) =>
  value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;')

/** Las entregas recibidas arriba del historial de la práctica, numeradas después de las que ya tiene. */
function withDeliveries(html, comision, practica) {
  const received = visibleDeliveries(`${comision}/${practica}`)
  if (received.length === 0) return html
  const previous = (html.match(/º ENTREGA/g) ?? []).length
  const blocks = received.map((d, i) => `<div class="w3-padding entrega">
        <div class="w3-row w3-padding-4"><div class="w3-col"><strong>${previous + i + 1}º ENTREGA</strong></div></div>
        <div class="w3-row w3-padding-4"><div class="w3-col m3">Fecha y hora:</div><div class="w3-col m9">${d.fecha}</div></div>
        <div class="w3-row w3-padding-4"><div class="w3-col m3">Pr&aacute;ctica enviada:</div><div class="w3-col m9"><div>
            <a href="https://miel.unlam.edu.ar/portafolio/event/descargarEntrega/comision/${comision}/id/${d.id}" class="link" target="_blank">${escapeHtml(d.archivo)}</a>
        </div></div></div>${d.grupo ? `
        <div class="w3-row w3-padding-4"><div class="w3-col m3">Entrega grupal:</div><div class="w3-col m9">S&Iacute; - <strong>${escapeHtml(d.grupo)}</strong><br />- ALUMNO, PRUEBA (10000009)</div></div>` : ''}
        <div class="w3-row w3-padding-4"><div class="w3-col m3">Mensaje:</div><div class="w3-col m9">${escapeHtml(d.mensaje)}</div></div>
    </div>`)
  // El historial va de lo más nuevo a lo más viejo: la última entrega queda primera.
  return html.replace('<div class="w3-padding correccion">', `${blocks.reverse().join('\n')}\n<div class="w3-padding correccion">`)
}

/** En la lista de prácticas, la columna "Entrega" de cada práctica entregada lleva la fecha de la última. */
function withDeliveredList(html, comision) {
  for (const key of deliveries.keys()) {
    const [deliveredIn, practica] = key.split('/')
    const received = visibleDeliveries(key)
    if (deliveredIn !== comision || received.length === 0) continue
    const row = new RegExp(`(/portafolio/entregas/comision/${comision}/id/${practica}"[^>]*>\\s*\\[ENTREGAR / VER\\]\\s*</a>\\s*</td>\\s*<td[^>]*>)[^<]*`)
    html = html.replace(row, (_match, before) => `${before}${received[received.length - 1].fecha}`)
  }
  return html
}

/** Lee un formulario `multipart/form-data`: los campos de texto y el nombre y el peso del archivo. */
async function readMultipart(req) {
  const boundary = /boundary=(.+)$/.exec(req.headers['content-type'] ?? '')?.[1]
  const chunks = []
  for await (const chunk of req) chunks.push(chunk)
  const body = Buffer.concat(chunks)
  const fields = {}
  let file = null
  if (!boundary) return { fields, file }
  const separator = Buffer.from(`--${boundary}`)
  let start = body.indexOf(separator)
  while (start !== -1) {
    const next = body.indexOf(separator, start + separator.length)
    if (next === -1) break
    const part = body.subarray(start + separator.length + 2, next - 2)
    const headerEnd = part.indexOf('\r\n\r\n')
    const headers = part.subarray(0, headerEnd).toString('utf8')
    const content = part.subarray(headerEnd + 4)
    const name = /name="([^"]*)"/.exec(headers)?.[1]
    const filename = /filename="([^"]*)"/.exec(headers)?.[1]
    if (filename !== undefined) file = { name: filename, bytes: content.length }
    else if (name) fields[name] = content.toString('utf8')
    start = next
  }
  return { fields, file }
}

const GROUPS = { 7003: 'Grupo 03' }

const pad = (n) => String(n).padStart(2, '0')
const timestamp = (now) =>
  `${pad(now.getDate())}/${pad(now.getMonth() + 1)}/${now.getFullYear()} ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`

/**
 * Un mensaje que manda la app: solo a docentes de la lista y con texto. Devuelve el mensaje guardado, o el
 * motivo por el que MIeL lo rechazaría.
 */
function receiveMessage(comision, fields, reply) {
  const recipients = Object.keys(fields).filter((name) => name.endsWith('[]'))
  if (recipients.length !== 1) return 'Un solo destinatario'
  const id = fields[recipients[0]].replace(comision === '1001' ? '' : new RegExp(`^${comision}`), '')
  const para = TEACHERS[recipients[0]]?.[id]
  if (!para) return 'El destinatario no es docente de la comisión'
  const html = Buffer.from(fields.texto ?? '', 'base64').toString('utf8')
  if (!html.trim()) return 'Falta el texto'
  if (reply && !/^\d+$/.test(fields.respondeA ?? '')) return 'Falta el mensaje que se responde'
  if (!reply && !(fields.asunto ?? '').trim()) return 'Falta el asunto'
  const message = {
    id: String(70700 + sentMessages.length),
    comision,
    fecha: timestamp(new Date()),
    para,
    asunto: reply ? 'RE: Entrega del TP 1' : fields.asunto.trim(),
    html
  }
  sentMessages.push(message)
  return message
}

/** Los mensajes mandados desde la app arriba de la bandeja de enviados, igual que en MIeL. */
function withSent(html, comision) {
  const rows = sentMessages
    .filter((m) => m.comision === comision)
    .reverse()
    .map((m) => `<tr>
                <td>${m.fecha.slice(0, 10)}</td>
                <td>${escapeHtml(m.para)}</td>
                <td class="w3-right-align"></td>
                <td><a class="verMensaje" href="https://miel.unlam.edu.ar/mensajeria/verSalida/comision/${comision}/pag/1/from/salida/id/${m.id}">${escapeHtml(m.asunto)}</a></td>
                <td class="w3-right-align"></td>
                <td class="w3-hide-small"></td>
            </tr>`)
  return html.replace('<tbody>', `<tbody>\n${rows.join('\n')}`)
}

/** Un mensaje mandado desde la app, abierto: la página de prueba con sus datos. */
async function sentPage(message) {
  const html = await readFile(new URL('../fixtures/miel/enviado.html', import.meta.url), 'utf8')
  return html
    .replace('<h1 class="w3-left">Consulta sobre el TP 1</h1>', `<h1 class="w3-left">${escapeHtml(message.asunto)}</h1>`)
    .replace('Para: Docente, Ana', `Para: ${escapeHtml(message.para)}`)
    .replace('20/10/2026 21:05:40', message.fecha)
    .replace(/(<div class="w3-section contrastify">)[\s\S]*?(<\/div>)/, (_match, open, close) => `${open}${message.html}${close}`)
    .replace('/enviado/70601', `/enviado/${message.id}`)
    .replaceAll('/comision/1001', `/comision/${message.comision}`)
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

  if (req.method === 'POST' && pathname === '/__pruebas/entregas-mudas') {
    muteDeliveries = !muteDeliveries
    return res.end(muteDeliveries ? 'las entregas no responden' : 'las entregas responden')
  }

  if (req.method === 'POST' && pathname === '/__pruebas/entregas-tardias') {
    lateDeliveries = !lateDeliveries
    return res.end(lateDeliveries ? 'las entregas figuran a los 2 minutos' : 'las entregas figuran enseguida')
  }

  // Como en MIeL, el formulario se manda con el navegador y vuelve a la página de la práctica.
  const entrega = /^\/portafolio\/event\/nuevaEntrega\/comision\/(\d+)$/.exec(pathname)
  if (req.method === 'POST' && entrega && logged.has(sid)) {
    const comision = entrega[1]
    const { fields, file } = await readMultipart(req)
    if (!file || file.bytes === 0 || !/^\d+$/.test(fields.codPractica ?? '')) {
      res.statusCode = 400
      return res.end('Entrega incompleta')
    }
    const key = `${comision}/${fields.codPractica}`
    const now = new Date()
    deliveries.set(key, [
      ...(deliveries.get(key) ?? []),
      {
        id: String(96001 + [...deliveries.values()].flat().length),
        fecha: timestamp(now),
        archivo: file.name,
        grupo: fields.grupal === 'on' ? (GROUPS[fields.grupo] ?? `Grupo ${fields.grupo}`) : null,
        mensaje: fields.observaciones ?? '',
        visible: Date.now() + (lateDeliveries ? LATE_MS : 0)
      }
    ])
    console.log(`  entrega de ${file.name} (${file.bytes} bytes) para ${key}`)
    // La entrega quedó guardada, pero la respuesta no llega nunca.
    if (muteDeliveries) return
    res.statusCode = 302
    res.setHeader('Location', `/portafolio/entregas/comision/${comision}/id/${fields.codPractica}`)
    return res.end()
  }

  // Responder y Redactar: como en MIeL, el formulario se manda con el navegador y vuelve a la bandeja de enviados.
  const escrito = /^\/mensajeria\/event\/(enviarRespuesta|enviarMensaje)\/comision\/(\d+)$/.exec(pathname)
  if (req.method === 'POST' && escrito && logged.has(sid)) {
    const comision = escrito[2]
    const { fields } = await readMultipart(req)
    const message = receiveMessage(comision, fields, escrito[1] === 'enviarRespuesta')
    if (typeof message === 'string') {
      res.statusCode = 400
      return res.end(message)
    }
    console.log(`  mensaje ${message.id} para ${message.para} en ${comision}`)
    // El mensaje quedó guardado, pero la respuesta no llega nunca.
    if (muteMessages) return
    if (lostMessages) sentMessages.splice(sentMessages.indexOf(message), 1)
    res.statusCode = 302
    res.setHeader('Location', `/mensajeria/salida/comision/${comision}`)
    return res.end()
  }

  if (req.method === 'POST' && pathname === '/__pruebas/mensajes-perdidos') {
    lostMessages = !lostMessages
    return res.end(lostMessages ? 'los mensajes no se guardan' : 'los mensajes se guardan')
  }

  if (req.method === 'POST' && pathname === '/__pruebas/mensajes-mudos') {
    muteMessages = !muteMessages
    return res.end(muteMessages ? 'los mensajes no responden' : 'los mensajes responden')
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

  if (req.method === 'POST' && pathname === '/__pruebas/material-roto') {
    brokenMaterial = !brokenMaterial
    return res.end(brokenMaterial ? 'los archivos del material responden 404' : 'los archivos del material vuelven a bajar')
  }

  // El aviso que manda la página al abrir un link o un video del material.
  if (req.method === 'GET' && pathname.startsWith('/contenido/event/marcarElementoDescargadoAjax/comision/') && logged.has(sid)) {
    return res.end('1')
  }

  // Un archivo del material: un PDF de prueba, o una imagen si se pide un .png. Sin sesión, el ingreso.
  const descarga = /^\/contenido\/event\/descargarElemento\/comision\/\d+\/a\/([^/]+)\/id\/\d+$/.exec(pathname)
  if (req.method === 'GET' && descarga && logged.has(sid)) {
    if (brokenMaterial) {
      res.statusCode = 404
      return res.end()
    }
    const name = decodeURIComponent(descarga[1] ?? '').replace(/^.*\\_/, '')
    const png = /\.png$/i.test(name)
    res.setHeader('Content-Type', png ? 'image/png' : 'application/pdf')
    return res.end(png ? TEST_PNG : testPdf(name))
  }

  // Simula el vencimiento de la sesión de un día para el otro.
  if (req.method === 'POST' && pathname === '/__pruebas/vencer-sesiones') {
    logged.clear()
    return res.end('ok')
  }

  res.setHeader('Content-Type', 'text/html; charset=UTF-8')
  for (const [pattern, name] of PAGES) {
    const match = pattern.exec(pathname)
    if (req.method === 'GET' && match && logged.has(sid)) {
      const sent = name === 'enviado' && sentMessages.find((m) => m.comision === match[1] && m.id === match[2])
      if (sent) return res.end(await sentPage(sent))
      const html = await internalPage(name, match[1], match[2])
      if (name === 'enviados') return res.end(withSent(html, match[1]))
      return res.end(name === 'practicas' ? withDeliveredList(html, match[1]) : html)
    }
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
