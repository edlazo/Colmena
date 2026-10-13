import { session, type Cookie, type CookiesSetDetails, type Session } from 'electron'
import { MielError, type MielRequest, type MielResponse, type MielSession } from '../core/miel/session'
import type { EncryptedFile } from './encrypted-file'

const REQUEST_TIMEOUT_MS = 30_000

/** Peticiones a MIeL con el motor de Chrome de Electron, igual que un navegador. */
export class ElectronMielSession implements MielSession {
  private readonly baseUrl: string
  private readonly cookieFile: EncryptedFile
  private readonly ses: Session
  private restored: Promise<void> | null = null

  constructor(baseUrl: string, cookieFile: EncryptedFile) {
    this.baseUrl = baseUrl
    this.cookieFile = cookieFile
    // Partición solo en memoria: Chromium guardaría las cookies en disco sin encriptar.
    // La copia en disco la maneja `cookieFile`, encriptada.
    this.ses = session.fromPartition('miel')
  }

  async request(req: MielRequest): Promise<MielResponse> {
    await this.restore()

    const headers: Record<string, string> = {
      Referer: `${this.baseUrl}/`,
      Accept: req.ajax
        ? 'application/json, text/javascript, */*; q=0.01'
        : 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8'
    }
    if (req.ajax) headers['X-Requested-With'] = 'XMLHttpRequest'

    let body: string | undefined
    if (req.form) {
      headers['Content-Type'] = 'application/x-www-form-urlencoded; charset=UTF-8'
      headers['Origin'] = this.baseUrl
      body = new URLSearchParams(req.form).toString()
    }

    try {
      const res = await this.ses.fetch(this.baseUrl + req.path, {
        method: req.method,
        headers,
        body,
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS)
      })
      return { status: res.status, body: await res.text() }
    } catch {
      throw new MielError('network', 'No se pudo conectar con MIeL')
    }
  }

  async hasCookies(): Promise<boolean> {
    await this.restore()
    return (await this.currentCookies()).length > 0
  }

  async persist(): Promise<void> {
    await this.cookieFile.write(JSON.stringify(await this.currentCookies()))
  }

  async clear(): Promise<void> {
    await this.restore()
    await this.ses.clearStorageData({ storages: ['cookies'] })
    await this.cookieFile.remove()
  }

  private currentCookies(): Promise<Cookie[]> {
    return this.ses.cookies.get({ url: this.baseUrl })
  }

  /** Carga una sola vez las cookies guardadas de la vez anterior. */
  private restore(): Promise<void> {
    this.restored ??= this.loadSavedCookies()
    return this.restored
  }

  private async loadSavedCookies(): Promise<void> {
    const text = await this.cookieFile.read()
    if (text === null) return

    let saved: unknown
    try {
      saved = JSON.parse(text)
    } catch {
      return
    }
    if (!Array.isArray(saved)) return

    const now = Date.now() / 1000
    for (const cookie of saved as Cookie[]) {
      if (cookie.expirationDate !== undefined && cookie.expirationDate <= now) continue
      const details: CookiesSetDetails = {
        url: this.baseUrl,
        name: cookie.name,
        value: cookie.value,
        path: cookie.path,
        secure: cookie.secure,
        httpOnly: cookie.httpOnly,
        expirationDate: cookie.expirationDate,
        sameSite: cookie.sameSite
      }
      if (!cookie.hostOnly) details.domain = cookie.domain
      try {
        await this.ses.cookies.set(details)
      } catch {
        // Una cookie que Chromium no acepta se descarta; a lo sumo hay que iniciar sesión de nuevo.
      }
    }
  }
}
