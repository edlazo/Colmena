import type { FormularioDeEntrega, OpcionDeEntrega } from '../../shared/entregas'
import { all, attr, first, parseHtml, richText, text, type Element, type Root } from './html'

/**
 * Lectura de las páginas de MIeL. Cada función recibe el HTML de una página y devuelve
 * sus datos. Si la página no es la esperada lanza un error: es preferible avisar que
 * guardar datos equivocados.
 */

/** Las fechas van como `aaaa-mm-dd`, o `aaaa-mm-ddThh:mm:ss` cuando MIeL informa la hora. */
/** La página principal: las comisiones y el nombre de la persona, como lo escribe MIeL ("APELLIDO, NOMBRES"). */
export interface PaginaPrincipal {
  comisiones: Comision[]
  /** `null` si MIeL no lo muestra. */
  nombre: string | null
}

export interface Comision {
  id: string
  nombre: string
  /** Código de la materia, por ejemplo `3621`. */
  codigo: string
  /** Código de la comisión, por ejemplo `01-1300`. */
  comision: string
  rol: string
  /** Contadores de no leídos que muestra la página principal. */
  sinLeer: { mensajes: number; foro: number }
}

export interface MensajeResumen {
  id: string
  fecha: string
  remitente: string
  asunto: string
  leido: boolean
  adjunto: boolean
  /** Mensaje generado por una entrega o una corrección de una práctica. */
  dePractica: boolean
}

export interface BandejaDeEntrada {
  mensajes: MensajeResumen[]
  /** Cantidad de páginas de la bandeja; `mensajes` trae solo la primera. */
  paginas: number
}

export interface TemaForo {
  id: string
  titulo: string
  descripcion: string
  publico: boolean
  abierto: boolean
  mensajes: number
  ultimoMensaje: string | null
  sinLeer: number
}

export interface Practica {
  /** `0` es el renglón "Otras prácticas", que existe en todas las comisiones. */
  id: string
  nombre: string
  /** Unidad o grupo bajo el que MIeL muestra la práctica. */
  unidad: string
  /** `Obligatoria`, `Opcional` o el texto que muestre MIeL. */
  tipo: string
  vencimiento: string | null
  entrega: string | null
  correccion: string | null
  estado: string | null
  nota: string | null
}

/** Una entrega hecha, tal como figura en el historial de la práctica. */
export interface EntregaHecha {
  tipo: 'entrega'
  /** 1 para "1º ENTREGA"; una entrega nueva se suma a las anteriores. */
  numero: number | null
  fecha: string
  archivo: string | null
  /** Nombre del grupo si fue grupal, por ejemplo `Grupo 03`. */
  grupo: string | null
  /** Mensaje para el docente. */
  mensaje: string | null
}

/** Una corrección del docente. Puede llegar sin entrega, por ejemplo para marcarla vencida. */
export interface Correccion {
  tipo: 'correccion'
  fecha: string
  /** `VISTO`, `VENCIDO`, `APROBADO` o lo que escriba MIeL. */
  estado: string | null
  nota: string | null
  observaciones: string | null
  corrector: string | null
}

export type PasoHistorial = EntregaHecha | Correccion

export interface Evento {
  fecha: string
  /** Comisión a la que pertenece, o `null` si no corresponde a ninguna de las propias. */
  comisionId: string | null
  /** Texto de la columna "Curso/Comisión" tal como lo muestra MIeL. */
  curso: string
  nombre: string
  lugar: string
  horario: string
}

/** Un mensaje abierto. Abrirlo lo marca como leído en MIeL. */
export interface MensajeCompleto {
  id: string
  asunto: string
  remitente: string
  /** Rol de quien lo mandó, por ejemplo `Tutor/a` o `Alumno/a`. */
  rol: string
  fecha: string
  /** Cuerpo del mensaje, con un renglón por párrafo. */
  texto: string
}

/**
 * A quién se le escribe, como lo manda MIeL: un campo `<tipo>[]` con el número. `tutores` con `0` es
 * "Todos los tutores".
 */
export interface Destinatario {
  tipo: string
  id: string
}

/** Un docente de la lista de destinatarios. */
export interface Docente extends Destinatario {
  nombre: string
}

/** Lo que hace falta para responder un mensaje recibido: a quién y el número del mensaje. */
export interface Respuesta {
  respondeA: string
  /** Quien escribió el mensaje: MIeL lo deja fijo como destinatario. */
  destinatario: Destinatario
}

/** Una fila de la bandeja de enviados. La fecha va sin hora. */
export interface MensajeEnviado {
  id: string
  fecha: string
  destinatario: string
  asunto: string
}

/** Un mensaje enviado abierto. */
export interface MensajeEnviadoCompleto {
  id: string
  asunto: string
  para: string
  fecha: string
  texto: string
}

/** Una publicación dentro de un tema del foro. */
export interface PublicacionForo {
  id: string
  /** Publicación con la que empieza el hilo; es la misma `id` si no es una respuesta. */
  hiloId: string
  autor: string
  /** Rol de quien publicó, sin la comisión: `Tutor/a`, `Alumno/a`. */
  rol: string
  fecha: string
  texto: string
}

/** Una carpeta del material de una comisión (MIeL las arma por tema), con sus secciones en orden. */
export interface CarpetaMaterial {
  nombre: string
  descripcion: string | null
  secciones: SeccionMaterial[]
}

/** Un grupo dentro de una carpeta: una clase, las guías, la bibliografía. */
export interface SeccionMaterial {
  nombre: string
  descripcion: string | null
  elementos: ElementoMaterial[]
}

export interface ElementoMaterial {
  id: string
  /** Los archivos se bajan; de los links y los videos se guarda solo la dirección. */
  tipo: 'archivo' | 'link' | 'video'
  nombre: string
  descripcion: string | null
  /** `Obligatoria`, `Complementaria` o el texto que muestre MIeL. */
  lectura: string
  subida: string
  /** Aproximado: MIeL lo redondea a KB. `null` en links y videos. */
  bytes: number | null
  /** Ruta de descarga en MIeL si es un archivo; la dirección completa si es un link o un video. */
  url: string
  /** Nombre del archivo con su extensión, por ejemplo `guia-1.pdf`. `null` en links y videos. */
  archivo: string | null
}

/** La página pide iniciar sesión: la sesión venció. */
export class NotLoggedInError extends Error {
  constructor() {
    super('La sesión de MIeL venció')
    this.name = 'NotLoggedInError'
  }
}

/** La página no tiene la forma esperada: MIeL cambió o respondió otra cosa. */
export class UnexpectedPageError extends Error {
  constructor(detalle: string) {
    super(`No se pudo leer la página de MIeL: ${detalle}`)
    this.name = 'UnexpectedPageError'
  }
}

/** Lee una página y, si parece que la sesión venció, vuelve a entrar una sola vez y la lee de nuevo. */
export async function readAgainIfExpired<T>(read: () => Promise<T>, ensureSession: () => Promise<boolean>, signal?: AbortSignal): Promise<T> {
  try {
    return await read()
  } catch (err) {
    if (signal?.aborted) throw err
    // Con la sesión vencida, MIeL a veces muestra el ingreso y a veces otra página.
    const maybeExpired = err instanceof NotLoggedInError || err instanceof UnexpectedPageError
    if (!maybeExpired || !(await ensureSession())) throw err
    return read()
  }
}

/** El nombre de arriba a la derecha de la página principal, antes de "Mi perfil". */
export function parseUserName(html: string): string | null {
  const block = first('.nombreUsuario', parseHtml(html))
  // El primer texto es el nombre; después vienen los enlaces y sus separadores "·".
  const nombre = block?.children.find((child) => child.type === 'text' && text(child) !== '')
  return nombre ? text(nombre) : null
}

export function parseMainPage(html: string): Comision[] {
  const doc = openPage(html, 'Materias activas')
  return all('.materia-bloque', doc).map((block) => {
    const id = requireId(attr(block, 'data-id'), 'una materia sin número de comisión')
    // "3621 - Com: 01-1300 - Alumno/a"
    const detalle = text(first('.materia-descripcion > .w3-small', block)).split(' - ')
    const comision = detalle.find((part) => part.startsWith('Com:'))
    if (detalle.length < 3 || comision === undefined) {
      throw new UnexpectedPageError(`la materia ${id} no tiene código y comisión`)
    }

    const badge = (section: string): number =>
      Number(text(first(`a[href*="/${section}/comision/"] .w3-badge`, block))) || 0

    return {
      id,
      nombre: text(first('.materia-titulo', block)),
      codigo: detalle[0] ?? '',
      comision: comision.slice('Com:'.length).trim(),
      rol: detalle.at(-1) ?? '',
      sinLeer: { mensajes: badge('mensajeria/entrada'), foro: badge('forov2/temas') }
    }
  })
}

export function parseInbox(html: string): BandejaDeEntrada {
  const doc = openPage(html, 'Bandeja de Entrada')
  const mensajes = dataRows('table.tabla-mensajes', doc).map(({ row, cells }) => {
    const [fecha, remitente, adjunto] = cells
    const link = first('a.verMensaje', row)
    const boton = first('.botonLeido', row)
    return {
      id: requireId(idFromHref(link, 'id'), 'un mensaje sin número'),
      fecha: requireDate(text(fecha ?? null), 'un mensaje'),
      remitente: text(remitente ?? null),
      asunto: text(link),
      leido: boton ? attr(boton, 'data-estado') === '1' : (attr(row, 'class') ?? '').includes('mensaje-leido'),
      adjunto: adjunto !== undefined && adjunto.children.some((child) => child.type === 'tag'),
      dePractica: boton !== null && attr(boton, 'data-practica') !== '0'
    }
  })

  const paginas = /P[aá]gina \d+ de (\d+)/.exec(text(first('main', doc)))
  return { mensajes, paginas: paginas ? Number(paginas[1]) : 1 }
}

export function parseForumTopics(html: string): TemaForo[] {
  const doc = openPage(html, 'Temas')
  return all('.foro-tema', doc).map((tema) => {
    const descripcion = first('.w3-padding-4', tema)
    const etiqueta = descripcion ? first('.w3-text-indigo', descripcion) : null
    // "42 mensajes · Último mensaje 13/10/2026 13:17:23"
    const pie = text(first('.w3-text-grey', tema))
    const ultimo = /(\d{2}\/\d{2}\/\d{4} \d{2}:\d{2}:\d{2})/.exec(pie)

    return {
      id: requireId(idFromHref(first('a', tema), 'tema'), 'un tema del foro sin número'),
      titulo: text(first('strong', tema)),
      // La etiqueta "Tema público" va dentro del mismo bloque que la descripción.
      descripcion: text(descripcion?.children.filter((child) => child !== etiqueta) ?? null),
      publico: etiqueta !== null,
      abierto: attr(first('.foro-icono', tema), 'title') === 'Tema abierto',
      mensajes: Number(/(\d+) mensajes?/.exec(pie)?.[1] ?? 0),
      ultimoMensaje: ultimo ? parseMielDate(ultimo[1] ?? '') : null,
      sinLeer: Number(text(first('.badge-icono', tema))) || 0
    }
  })
}

export function parsePracticas(html: string): Practica[] {
  const doc = openPage(html, 'Prácticas')
  return dataRows('main table', doc).map(({ cells }) => {
    if (cells.length < 8) throw new UnexpectedPageError('la tabla de prácticas cambió de columnas')
    const [practica, tipo, vencimiento, detalle, entrega, correccion, estado, nota] = cells as [
      Element, Element, Element, Element, Element, Element, Element, Element
    ]
    // La primera celda trae la unidad, un salto de línea y el enlace con el nombre.
    const unidad = text(practica.children.filter((child) => child.type === 'text'))
    return {
      id: requireId(idFromHref(first('a', detalle), 'id'), 'una práctica sin número'),
      nombre: text(first('a', practica)) || unidad,
      unidad,
      tipo: text(tipo),
      vencimiento: dateOrText(vencimiento),
      entrega: dateOrText(entrega),
      correccion: dateOrText(correccion),
      estado: optional(estado),
      nota: optional(nota)
    }
  })
}

/**
 * Historial de una práctica: entregas y correcciones, de la más nueva a la más vieja. De una
 * entrega grupal se guarda solo el nombre del grupo: la lista trae nombres y DNI de otros alumnos.
 */
export function parsePractica(page: string | Root): PasoHistorial[] {
  const doc = openPage(page, 'Entrega de prácticas')
  return all('main .entrega, main .correccion', doc).map((block) => {
    // Cada dato es un renglón con la etiqueta a la izquierda (m3) y el valor a la derecha (m9).
    const field = (label: string): Element | null => {
      const row = all('.w3-row', block).find((r) => plain(text(first('.m3', r))).startsWith(plain(label)))
      return row ? first('.m9', row) : null
    }
    const value = (label: string): string | null => {
      const cell = field(label)
      return cell ? optional(cell) : null
    }
    const fecha = requireDate(text(field('Fecha y hora')), 'un paso del historial de la práctica')

    if ((attr(block, 'class') ?? '').split(/\s+/).includes('correccion')) {
      const observaciones = richText(field('Observaciones'))
      return {
        tipo: 'correccion',
        fecha,
        estado: value('Estado'),
        nota: value('Calificación'),
        observaciones: /^-*$/.test(observaciones) ? null : observaciones,
        corrector: value('Corregido por')
      }
    }
    const grupal = field('Entrega grupal')
    const enviada = field('Práctica enviada')
    return {
      tipo: 'entrega',
      numero: Number(/(\d+)/.exec(text(first('strong', block)))?.[1] ?? 0) || null,
      fecha,
      archivo: (enviada && text(first('a', enviada))) || null,
      grupo: grupal && plain(text(grupal)).startsWith('si') ? text(first('strong', grupal)) || null : null,
      mensaje: value('Mensaje')
    }
  })
}

/**
 * El formulario "Nueva entrega" del detalle de una práctica, o `null` si MIeL no lo muestra.
 * Solo se lee lo que hace falta para entregar: los docentes, si es grupal y los grupos.
 */
export function parseDeliveryForm(html: string): FormularioDeEntrega | null {
  return deliveryForm(openPage(html, 'Entrega de prácticas'), html)
}

function deliveryForm(doc: Root, html: string): FormularioDeEntrega | null {
  const form = first('#formNuevaEntrega', doc)
  if (!form) return null
  // La primera opción de cada desplegable es "-- Seleccione… --", sin valor.
  const options = (selector: string): OpcionDeEntrega[] =>
    all(`${selector} option`, form)
      .map((option) => ({ id: attr(option, 'value') ?? '', nombre: text(option) }))
      .filter((option) => /^\d+$/.test(option.id))

  // La app manda la entrega a esta dirección: si MIeL la cambia, mejor no entregar a ciegas.
  if (!/^(https?:\/\/[^/]+)?\/portafolio\/event\/nuevaEntrega\/comision\/\d+$/.test(attr(form, 'action') ?? '')) {
    throw new UnexpectedPageError('el formulario de entrega se manda a otra dirección')
  }
  const codPractica = attr(first('#codPractica', form), 'value') ?? ''
  if (!/^\d+$/.test(codPractica)) throw new UnexpectedPageError('el formulario de entrega no trae el número de la práctica')
  const docentes = options('#tutorDestinatario')
  const casilla = first('#grupal', form)
  if (docentes.length === 0) throw new UnexpectedPageError('el formulario de entrega no trae docentes')
  return {
    codPractica,
    docentes,
    // MIeL marca la casilla con un script al cargar la página, no con `checked`.
    grupal: casilla !== null && /\$\(\s*['"]#grupal['"]\s*\)\.click\(\)/.test(html),
    grupos: casilla ? options('#grupo') : []
  }
}

export function parseCalendar(html: string): Evento[] {
  const doc = openPage(html, 'Eventos')
  const comisiones = new Map(
    all('#filtroComision option', doc).map((option) => [text(option), attr(option, 'value') ?? ''])
  )

  return dataRows('main table', doc).map(({ cells }) => {
    const [fecha, curso, nombre, lugar, horario] = cells
    const cursoTexto = text(curso ?? null)
    const comisionId = comisiones.get(cursoTexto)
    return {
      fecha: requireDate(text(fecha ?? null), 'un evento'),
      // Los valores -1 y 0 del filtro son "todos" y "calendario personal".
      comisionId: comisionId !== undefined && Number(comisionId) > 0 ? comisionId : null,
      curso: cursoTexto,
      nombre: text(nombre ?? null),
      lugar: text(lugar ?? null),
      horario: text(horario ?? null)
    }
  })
}

/** Convierte `dd/mm/aaaa` o `dd/mm/aaaa hh:mm[:ss]` al formato de la app. `null` si no es una fecha. */
export function parseMielDate(value: string): string | null {
  const match = /^(\d{2})\/(\d{2})\/(\d{4})(?: (\d{2}):(\d{2})(?::(\d{2}))?)?$/.exec(value.trim())
  if (!match) return null
  const [, day, month, year, hour, minute, second] = match
  const date = `${year}-${month}-${day}`
  return hour === undefined ? date : `${date}T${hour}:${minute}:${second ?? '00'}`
}

/** La página de una práctica, leída una vez: su formulario de entrega y cuántas entregas muestra su historial. */
export function parseDeliveryPage(html: string): { form: FormularioDeEntrega | null; entregas: number } {
  const doc = openPage(html, 'Entrega de prácticas')
  return { form: deliveryForm(doc, html), entregas: parsePractica(doc).filter((paso) => paso.tipo === 'entrega').length }
}

/** ¿Es la página de ingreso? Así responde MIeL cuando la sesión venció. */
export function isLoginPage(page: string | Root): boolean {
  return first('#formLogin', typeof page === 'string' ? parseHtml(page) : page) !== null
}

function openPage(page: string | Root, heading: string): Root {
  const doc = typeof page === 'string' ? parseHtml(page) : page
  if (isLoginPage(doc)) throw new NotLoggedInError()

  const found = text(first('main h1', doc))
  if (!plain(found).includes(plain(heading))) {
    throw new UnexpectedPageError(`se esperaba "${heading}" y llegó "${found.slice(0, 60)}"`)
  }
  return doc
}

/** Filas con datos de las tablas que coinciden con `selector`, sin las de encabezado. */
function dataRows(selector: string, root: Root): { row: Element; cells: Element[] }[] {
  return all(`${selector} tr`, root)
    .map((row) => ({ row, cells: all('td', row) }))
    .filter(({ cells }) => cells.length > 0)
}

/** Número que sigue a `/<name>/` en la dirección de un enlace. */
function idFromHref(link: Element | null, name: string): string | null {
  return new RegExp(`/${name}/(\\d+)`).exec(attr(link, 'href') ?? '')?.[1] ?? null
}

function requireId(id: string | null, problem: string): string {
  if (id === null || !/^\d+$/.test(id)) throw new UnexpectedPageError(`hay ${problem}`)
  return id
}

function requireDate(value: string, what: string): string {
  const date = parseMielDate(value)
  if (date === null) throw new UnexpectedPageError(`${what} tiene una fecha ilegible: "${value.slice(0, 30)}"`)
  return date
}

/** MIeL muestra `---` cuando un dato todavía no existe. */
function optional(cell: Element): string | null {
  const value = text(cell)
  return value === '' || /^-+$/.test(value) ? null : value
}

/** Fecha en el formato de la app, o el texto tal cual si MIeL lo escribe de otra forma. */
function dateOrText(cell: Element): string | null {
  const value = optional(cell)
  return value === null ? null : (parseMielDate(value) ?? value)
}

/** Sin acentos ni mayúsculas, para comparar títulos. */
function plain(value: string): string {
  return value
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
}

/** Fecha con hora tal como la escribe MIeL: `25/09/2026 10:45:02`. */
const DATE_TIME = /(\d{2}\/\d{2}\/\d{4} \d{2}:\d{2}:\d{2})/

/** Lo que comparten un mensaje recibido y uno enviado, abiertos: la cabecera, el asunto, la fecha con hora y el texto. */
function readOpenMessage(html: string, what: string): { doc: Root; header: Element; asunto: string; fecha: string; texto: string } {
  const doc = parseHtml(html)
  if (isLoginPage(doc)) throw new NotLoggedInError()
  const header = first('main .w3-row.w3-section .w3-rest', doc)
  if (!header) throw new UnexpectedPageError(`${what} no tiene la forma esperada`)
  return {
    doc,
    header,
    asunto: text(first('main h1', doc)),
    fecha: requireDate(DATE_TIME.exec(text(header))?.[1] ?? '', what),
    texto: richText(first('.contrastify', header))
  }
}

export function parseMessage(html: string): MensajeCompleto {
  const { doc, header, asunto, fecha, texto } = readOpenMessage(html, 'el mensaje')
  const id = attr(first('#respondeA', doc), 'value')
  if (!id) throw new UnexpectedPageError('el mensaje no tiene la forma esperada')

  // "De: Apellido, Nombre" y al lado "· Tutor/a".
  const remitente = text(first('.w3-medium', header)).replace(/^De:\s*/, '')
  const rol = text(first('span.w3-text-grey', header)).replace(/^[·\s]+/, '')
  return { id: requireId(id, 'un mensaje sin número'), asunto, remitente, rol, fecha, texto }
}

/**
 * El formulario para responder un mensaje recibido, o `null` si MIeL no ofrece a quién responderle.
 * El destinatario lo deja fijo un script de la página (`var remitente = {…}`).
 */
export function parseReplyForm(html: string): Respuesta | null {
  const doc = parseHtml(html)
  if (isLoginPage(doc)) throw new NotLoggedInError()
  const form = first('#formResponder', doc)
  if (!form) return null
  checkForm(form, /\/mensajeria\/event\/enviarRespuesta\/comision\/\d+$/, ['#respondeA', '#textoBase64[name=texto]'])
  const respondeA = requireId(attr(first('#respondeA', form), 'value'), 'una respuesta sin el número del mensaje')

  // Como el script de MIeL: sin remitente, responde a `destinatario[0]`. Esa rama todavía no se vio en
  // una página real; si su forma es otra, el mensaje queda como "no se puede responder".
  const contacto = scriptValue(html, 'remitente') ?? (scriptValue(html, 'destinatario') as unknown[] | null)?.[0]
  if (contacto === null || contacto === undefined) return null
  const { contactId, contactType } = contacto as { contactId?: unknown; contactType?: unknown }
  const id = String(contactId ?? '')
  const tipo = String(contactType ?? '')
  // El tipo va como nombre de campo (`<tipo>[]`): solo letras y guion bajo.
  if (!/^\d+$/.test(id) || !/^[a-zA-Z_]+$/.test(tipo)) throw new UnexpectedPageError('el remitente del mensaje no tiene la forma esperada')
  return { respondeA, destinatario: { tipo, id } }
}

/** El valor de `var <name> = …;` en un script de la página, o `null` si no está. Va hasta el final del renglón. */
function scriptValue(html: string, name: string): unknown {
  const value = new RegExp(`var ${name} = (.*);\\s*$`, 'm').exec(html)?.[1]
  if (value === undefined) return null
  try {
    return JSON.parse(value) as unknown
  } catch {
    throw new UnexpectedPageError(`el ${name} del mensaje no se puede leer`)
  }
}

/** Los docentes a los que se les puede escribir desde Redactar. De los alumnos de la lista no se lee nada. */
export function parseComposeForm(html: string): Docente[] {
  const doc = openPage(html, 'Nuevo mensaje')
  const form = first('#formRedactar', doc)
  if (!form) throw new UnexpectedPageError('la página para redactar no trae el formulario')
  checkForm(form, /\/mensajeria\/event\/enviarMensaje\/comision\/\d+$/, ['#borrador', '#asunto', '#textoBase64[name=texto]'])

  const docentes = all('#listaDestinatarios a[data-type="tutor"], #listaDestinatarios a[data-type="tutores"]', form).map((link) => {
    // El `title` trae el nombre limpio; si falta, el texto propio del enlace (el ícono de adentro dice "school").
    const nombre = (attr(link, 'title') ?? '').trim() || text(link.children.filter((child) => child.type === 'text'))
    if (nombre === '') throw new UnexpectedPageError('hay un docente sin nombre')
    return { tipo: attr(link, 'data-type') ?? '', id: requireId(attr(link, 'data-id'), 'un docente sin número'), nombre }
  })
  if (docentes.length === 0) throw new UnexpectedPageError('la página para redactar no trae docentes')
  return docentes
}

/** La primera página de la bandeja de enviados, del más nuevo al más viejo. */
export function parseSentList(html: string): MensajeEnviado[] {
  const doc = openPage(html, 'Bandeja de Salida')
  return dataRows('table.tabla-mensajes', doc).map(({ row, cells }) => {
    const link = first('a.verMensaje', row)
    return {
      id: requireId(idFromHref(link, 'id'), 'un mensaje enviado sin número'),
      fecha: requireDate(text(cells[0] ?? null), 'un mensaje enviado'),
      destinatario: text(cells[1] ?? null),
      asunto: text(link)
    }
  })
}

/** Un mensaje enviado abierto: lo que hace falta para reconocer uno recién mandado. */
export function parseSentMessage(html: string): MensajeEnviadoCompleto {
  const { header, asunto, fecha, texto } = readOpenMessage(html, 'el mensaje enviado')
  // El número solo figura en el enlace para reenviarlo. El texto del mensaje está en la misma cabecera:
  // un enlace a otro enviado dentro del texto no cuenta.
  const body = first('.contrastify', header)
  const reenviar = all('a[href*="/enviado/"]', header).find((link) => !isInside(link, body))
  const para = all('.w3-text-grey', header)
    .map((line) => text(line))
    .find((line) => line.startsWith('Para:'))
    ?.replace(/^Para:\s*/, '')
  // Sin destinatario, la comprobación del envío no tendría con qué comparar.
  if (!para) throw new UnexpectedPageError('el mensaje enviado no dice a quién fue')
  return { id: requireId(idFromHref(reenviar ?? null, 'enviado'), 'un mensaje enviado sin número'), asunto, para, fecha, texto }
}

function isInside(node: Element, container: Element | null): boolean {
  for (let parent = node.parent; parent; parent = parent.parent) if (parent === container) return true
  return false
}

/** La app manda los mensajes a esta dirección con estos campos: si MIeL los cambia, mejor no mandar a ciegas. */
function checkForm(form: Element, action: RegExp, fields: string[]): void {
  if (!action.test(attr(form, 'action') ?? '')) throw new UnexpectedPageError('el formulario de mensajes se manda a otra dirección')
  const missing = fields.find((field) => first(field, form) === null)
  if (missing) throw new UnexpectedPageError(`al formulario de mensajes le falta ${missing}`)
}

export function parseTopic(html: string): PublicacionForo[] {
  // El título es "Tema: <nombre>"; la lista de temas dice "Temas abiertos" y no tiene que pasar.
  const doc = openPage(html, 'Tema:')
  return all('li.foro-mensaje', doc).map((post) => {
    const id = requireId((attr(post, 'id') ?? '').replace('idMensaje-', ''), 'una publicación sin número')
    // Primero el nombre, después "Tutor/a (com 02-1600)" y "Enviado el 25/09/2026 10:45:02".
    const datos = all('.w3-text-gray', post).map((el) => text(el))
    const rol = (datos.find((d) => !d.startsWith('Enviado')) ?? '').replace(/\s*\(com[^)]*\)\s*$/, '')
    const enviado = DATE_TIME.exec(datos.find((d) => d.startsWith('Enviado')) ?? '')
    return {
      id,
      hiloId: attr(post, 'data-idmensajepadre') ?? id,
      autor: text(first('strong', post)),
      rol,
      fecha: requireDate(enviado?.[1] ?? '', 'una publicación del foro'),
      texto: richText(first('.foro-contenido-mensaje', post))
    }
  })
}

/**
 * Publicaciones de docentes: el foro queda sin las de alumnos, que no se guardan. Sin rol
 * (MIeL cambió la página) no cuenta como docente: ante la duda, no se guarda.
 */
export function isTeacher(rol: string): boolean {
  return rol.trim() !== '' && !/alumn/i.test(rol)
}

/** El material de una comisión: todas sus carpetas, secciones y archivos vienen en una sola página. */
export function parseMaterial(html: string): CarpetaMaterial[] {
  const doc = openPage(html, 'Archivos')
  const carpetas: CarpetaMaterial[] = []
  // Cada carpeta es un botón para desplegarla seguido de su contenido.
  for (const block of all('.w3-accordion > div', doc)) {
    const clases = (attr(block, 'class') ?? '').split(/\s+/)
    if (clases.includes('desplegarModulo')) {
      carpetas.push({ ...nameAndDescription(block), secciones: [] })
    } else if (clases.includes('w3-accordion-content')) {
      const carpeta = carpetas.at(-1)
      if (!carpeta) throw new UnexpectedPageError('hay material fuera de una carpeta')
      carpeta.secciones.push(...materialSections(block))
    }
  }
  return carpetas
}

/** Cada sección es un renglón de encabezado seguido de los renglones de sus archivos. */
function materialSections(content: Element): SeccionMaterial[] {
  const secciones: SeccionMaterial[] = []
  for (const row of all('tr', content)) {
    const encabezado = first('th', row)
    if (encabezado) {
      secciones.push({ ...nameAndDescription(encabezado), elementos: [] })
      continue
    }
    const seccion = secciones.at(-1)
    if (!seccion) throw new UnexpectedPageError('hay un archivo del material fuera de una sección')
    seccion.elementos.push(materialItem(row))
  }
  return secciones
}

const DOWNLOAD_PATH = /\/contenido\/event\/descargarElemento\/comision\/\d+\/a\/[^/]+\/id\/\d+$/

function materialItem(row: Element): ElementoMaterial {
  const cells = all('td', row)
  if (cells.length < 6) throw new UnexpectedPageError('la tabla del material cambió de columnas')
  const [, nombre, lectura, subida, tamano, descarga] = cells as [Element, Element, Element, Element, Element, Element]
  const link = first('a', descarga)
  const href = attr(link, 'href') ?? ''
  const base = {
    ...nameAndDescription(nombre),
    lectura: text(lectura),
    subida: requireDate(text(subida), 'un archivo del material')
  }

  // Los links y los videos llevan este botón: al abrirlos, la página avisa a MIeL con su número.
  const clases = (attr(link, 'class') ?? '').split(/\s+/)
  if (clases.includes('btnMarcarDescargado')) {
    return {
      ...base,
      id: requireId(attr(link, 'data-id-archivo'), 'un link del material sin número'),
      tipo: clases.includes('popup-video') ? 'video' : 'link',
      bytes: null,
      url: href,
      archivo: null
    }
  }
  const path = DOWNLOAD_PATH.exec(href)?.[0]
  if (!path) throw new UnexpectedPageError('un archivo del material no tiene enlace de descarga')
  return {
    ...base,
    id: requireId(idFromHref(link, 'id'), 'un archivo del material sin número'),
    tipo: 'archivo',
    bytes: parseSize(text(tamano)),
    url: path,
    archivo: (attr(link, 'title') ?? '').replace(/^Descargar\s+/, '') || null
  }
}

/** El nombre es el texto del bloque; la descripción, si hay, va en un `div` oculto adentro. */
function nameAndDescription(block: Element): { nombre: string; descripcion: string | null } {
  const descripcion = first('div', block)
  return { nombre: text(block.children.filter((child) => child !== descripcion)), descripcion: text(descripcion) || null }
}

/** `1.289 KB` en bytes, o `null` si no hay tamaño. */
function parseSize(value: string): number | null {
  const match = /^([\d.,]+)\s*(B|KB|MB|GB)$/i.exec(value)
  if (!match) return null
  const unit = ['B', 'KB', 'MB', 'GB'].indexOf((match[2] ?? '').toUpperCase())
  return Math.round(Number((match[1] ?? '').replace(/\./g, '').replace(',', '.')) * 1024 ** unit)
}
