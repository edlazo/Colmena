import type { MielPages } from '../sync/round'
import {
  parseCalendar,
  parseDeliveryPage,
  parseForumTopics,
  isLoginPage,
  NotLoggedInError,
  parseInbox,
  parseMainPage,
  parseMaterial,
  parseUserName,
  parseMessage,
  parsePractica,
  parsePracticas,
  parseTopic,
  type BandejaDeEntrada,
  type CarpetaMaterial,
  type Comision,
  type PaginaPrincipal,
  type Evento,
  type MensajeCompleto,
  type PasoHistorial,
  type Practica,
  type PublicacionForo,
  type TemaForo
} from './pages'
import type { FormularioDeEntrega } from '../../shared/entregas'
import { MielError, type MielSession } from './session'
import type { Upload } from './upload'

export type LoginResult = 'ok' | 'rejected' | 'blocked'

const Paths = {
  home: '/',
  login: '/principal/event/login/',
  isLogged: '/principal/event/isLogged/',
  mainPage: '/principal/interno/',
  inbox: (comisionId: string) => `/mensajeria/entrada/comision/${comisionId}`,
  forumTopics: (comisionId: string) => `/forov2/temas/comision/${comisionId}`,
  practicas: (comisionId: string) => `/portafolio/practicas/comision/${comisionId}`,
  practica: (comisionId: string, practicaId: string) => `/portafolio/entregas/comision/${comisionId}/id/${practicaId}`,
  nuevaEntrega: (comisionId: string) => `/portafolio/event/nuevaEntrega/comision/${comisionId}`,
  calendar: '/calendario/calendario/',
  material: (comisionId: string) => `/contenido/archivos/comision/${comisionId}`,
  message: (comisionId: string, mensajeId: string) =>
    `/mensajeria/verEntrada/comision/${comisionId}/pag/1/from/entrada/id/${mensajeId}`,
  topic: (comisionId: string, temaId: string) => `/forov2/mensajes/comision/${comisionId}/tema/${temaId}`
} as const

export class MielClient implements MielPages {
  private readonly session: MielSession

  constructor(session: MielSession) {
    this.session = session
  }

  /**
   * Hace un único intento de inicio de sesión. Nunca reintenta:
   * repetir un intento rechazado puede bloquear la cuenta.
   */
  async login(usuario: string, clave: string): Promise<LoginResult> {
    await this.openHomeIfNoPage()

    const res = await this.session.request({
      method: 'POST',
      path: Paths.login,
      form: { usuario, clave, recordar: 'on' },
      ajax: 'json'
    })
    if (res.status !== 200) {
      throw new MielError('unexpected', `El inicio de sesión respondió ${res.status}`)
    }

    switch (parseEstado(res.body)) {
      case 0:
        return 'ok'
      case 1:
      case 2:
        return 'rejected'
      case 3:
        return 'blocked'
      default:
        throw new MielError('unexpected', 'El inicio de sesión devolvió un estado desconocido')
    }
  }

  async isLogged(): Promise<boolean> {
    await this.openHomeIfNoPage()

    // El sitio hace esta consulta con `cache: false`, que agrega la hora a la dirección.
    const res = await this.session.request({
      method: 'GET',
      path: `${Paths.isLogged}?_=${Date.now()}`,
      ajax: 'any'
    })
    if (res.status !== 200) {
      throw new MielError('unexpected', `La consulta de sesión respondió ${res.status}`)
    }
    const body = res.body.trim()
    if (body === '1') return true
    if (body === '0') return false
    throw new MielError('unexpected', 'La consulta de sesión devolvió algo inesperado')
  }

  /** Página principal: las comisiones del usuario con sus contadores de no leídos. */
  async mainPage(signal?: AbortSignal): Promise<PaginaPrincipal> {
    const html = await this.open(Paths.mainPage, signal)
    return { comisiones: parseMainPage(html), nombre: parseUserName(html) }
  }

  /** Primera página de la bandeja de entrada. Listarla no marca ningún mensaje como leído. */
  async inbox(comisionId: string, signal?: AbortSignal): Promise<BandejaDeEntrada> {
    return parseInbox(await this.open(Paths.inbox(comisionId), signal))
  }

  async forumTopics(comisionId: string, signal?: AbortSignal): Promise<TemaForo[]> {
    return parseForumTopics(await this.open(Paths.forumTopics(comisionId), signal))
  }

  /** `manual`: la pide el usuario, por ejemplo al comprobar una entrega, y no la sincronización. */
  async practicas(comisionId: string, signal?: AbortSignal, manual = false): Promise<Practica[]> {
    return parsePracticas(await this.open(Paths.practicas(comisionId), signal, manual))
  }

  /** Historial de entregas y correcciones de una práctica. */
  async practica(comisionId: string, practicaId: string, signal?: AbortSignal, manual = false): Promise<PasoHistorial[]> {
    return parsePractica(await this.open(Paths.practica(comisionId, practicaId), signal, manual))
  }

  /**
   * El formulario de entrega de una práctica, que está en la misma página que su historial, y
   * cuántas entregas muestra ese historial: después de entregar tiene que haber una más.
   */
  async deliveryPage(comisionId: string, practicaId: string): Promise<{ form: FormularioDeEntrega | null; entregas: number }> {
    return parseDeliveryPage(await this.open(Paths.practica(comisionId, practicaId), undefined, true))
  }

  /**
   * Manda una entrega: el formulario "Nueva entrega" con su archivo, como lo envía el navegador.
   * Una sola vez: si falla, no se sabe si llegó y no se vuelve a mandar. Que la respuesta sea una
   * página de MIeL no prueba que haya llegado; para eso hay que volver a leer la práctica.
   */
  async deliver(comisionId: string, upload: Upload): Promise<void> {
    const res = await this.session.request({ method: 'POST', path: Paths.nuevaEntrega(comisionId), upload, manual: true })
    if (res.status < 200 || res.status >= 300) throw new MielError('unexpected', `MIeL respondió ${res.status} a la entrega`)
    if (isLoginPage(res.body)) throw new MielError('unexpected', 'MIeL respondió a la entrega con la página de ingreso')
  }

  /** Abre un mensaje. En MIeL queda marcado como leído. */
  async message(comisionId: string, mensajeId: string, signal?: AbortSignal): Promise<MensajeCompleto> {
    return parseMessage(await this.open(Paths.message(comisionId, mensajeId), signal))
  }

  /** Abre un tema del foro con todas sus publicaciones. En MIeL queda marcado como leído. */
  async topic(comisionId: string, temaId: string, signal?: AbortSignal): Promise<PublicacionForo[]> {
    return parseTopic(await this.open(Paths.topic(comisionId, temaId), signal))
  }

  async calendar(signal?: AbortSignal): Promise<Evento[]> {
    return parseCalendar(await this.open(Paths.calendar, signal))
  }

  /** Lista del material de una comisión. Leerla no baja ni marca nada. */
  async material(comisionId: string, signal?: AbortSignal): Promise<CarpetaMaterial[]> {
    return parseMaterial(await this.open(Paths.material(comisionId), signal))
  }

  /**
   * Baja un archivo del material. Con la sesión vencida, MIeL manda la página de ingreso en vez del
   * archivo: eso se avisa como sesión vencida, no se guarda como si fuera el archivo.
   */
  async download(path: string, signal?: AbortSignal, mode: { firstDownload?: boolean; manual?: boolean } = {}): Promise<Uint8Array> {
    if (!path.startsWith('/contenido/event/descargarElemento/') || path.includes('..')) {
      throw new MielError('unexpected', 'La dirección del archivo no es de MIeL')
    }
    const res = await this.session.request({ method: 'GET', path, download: true, ...mode }, signal)
    if (res.status !== 200) throw new MielError('unexpected', `MIeL respondió ${res.status} al bajar el archivo`)
    const bytes = res.bytes ?? new Uint8Array()
    if (isHtml(bytes) && isLoginPage(new TextDecoder().decode(bytes))) throw new NotLoggedInError()
    return bytes
  }

  /**
   * El aviso que manda la página de MIeL al abrir un link o un video: así queda marcado como visto,
   * igual que desde el navegador. Lo pide el usuario, no la sincronización.
   */
  async markOpened(comisionId: string, id: string): Promise<void> {
    const res = await this.session.request({
      method: 'GET',
      path: `/contenido/event/marcarElementoDescargadoAjax/comision/${comisionId}?id=${id}`,
      ajax: 'any',
      manual: true
    })
    if (res.status !== 200) throw new MielError('unexpected', `MIeL respondió ${res.status} al marcar el material como visto`)
  }

  /** Navega a una página de MIeL y devuelve su HTML. `manual`: la pidió el usuario, no la sincronización. */
  private async open(path: string, signal?: AbortSignal, manual = false): Promise<string> {
    const res = await this.session.request(manual ? { method: 'GET', path, manual } : { method: 'GET', path }, signal)
    if (res.status !== 200) {
      throw new MielError('unexpected', `MIeL respondió ${res.status} al abrir ${path}`)
    }
    return res.body
  }

  /**
   * En un navegador, el formulario y las consultas salen siempre desde una página ya cargada.
   * La portada también es la que entrega la cookie de sesión.
   * Si la portada no carga, no se manda nada más.
   */
  private async openHomeIfNoPage(): Promise<void> {
    if (this.session.currentPage() !== null) return

    const res = await this.session.request({ method: 'GET', path: Paths.home })
    if (res.status < 200 || res.status >= 300) {
      throw new MielError('unexpected', `La portada de MIeL respondió ${res.status}`)
    }
  }
}

/** ¿Empieza como una página web? Un PDF o una imagen nunca empiezan con `<`. */
function isHtml(bytes: Uint8Array): boolean {
  const start = new TextDecoder().decode(bytes.subarray(0, 512)).trimStart()
  return start.startsWith('<')
}

function parseEstado(body: string): number | null {
  try {
    const data: unknown = JSON.parse(body)
    if (typeof data === 'object' && data !== null && 'estado' in data) {
      const estado = Number(data.estado)
      return Number.isInteger(estado) ? estado : null
    }
  } catch {
    // Una respuesta que no es JSON se trata igual que un estado desconocido.
  }
  return null
}
