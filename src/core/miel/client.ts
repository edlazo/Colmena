import { MielError, type MielSession } from './session'

export type LoginResult = 'ok' | 'rejected' | 'blocked'

const Paths = {
  home: '/',
  login: '/principal/event/login/',
  isLogged: '/principal/event/isLogged/'
} as const

export class MielClient {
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
