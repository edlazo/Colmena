import { app, net, session, type Cookie, type CookiesSetDetails, type Session } from 'electron'
import { MielError, type MielRequest, type MielResponse, type MielSession } from '../core/miel/session'
import { multipartBody } from '../core/miel/upload'
import type { EncryptedFile } from './encrypted-file'
import { chromeAcceptLanguages, chromeRequestHeaders, chromeUserAgent } from './chrome-headers'

const REQUEST_TIMEOUT_MS = 30_000

/** Una entrega se da por perdida si pasa esto sin que avance la subida ni llegue la respuesta. */
const UPLOAD_IDLE_MS = 60_000

/** Peticiones a MIeL con el motor de Chrome de Electron, igual que un navegador. */
export class ElectronMielSession implements MielSession {
  private baseUrl: string
  private readonly cookieFile: EncryptedFile
  private readonly ses: Session
  private restored: Promise<void> | null = null
  private page: string | null = null

  constructor(baseUrl: string, cookieFile: EncryptedFile) {
    this.baseUrl = baseUrl
    this.cookieFile = cookieFile
    // Partición solo en memoria: Chromium guardaría las cookies en disco sin encriptar.
    // La copia en disco la maneja `cookieFile`, encriptada.
    this.ses = session.fromPartition('miel')
    // MIeL ve el mismo User-Agent e idiomas que si el usuario entrara desde Chrome.
    this.ses.setUserAgent(chromeUserAgent(process.versions.chrome), chromeAcceptLanguages(app.getLocale()))
  }

  /** El MIeL al que apunta: el de la carrera o el de ingreso. */
  get origin(): string {
    return this.baseUrl
  }

  /** Cambia de MIeL. Se llama antes de entrar, nunca con un pedido en curso. */
  setOrigin(url: string): void {
    this.baseUrl = url
  }

  currentPage(): string | null {
    return this.page
  }

  async request(req: MielRequest, signal?: AbortSignal): Promise<MielResponse> {
    await this.restore()
    signal?.throwIfAborted()

    try {
      const res = await this.send(req, signal)
      // Una navegación cambia la página abierta; un pedido del JavaScript del sitio o una descarga, no.
      if (!req.ajax && !req.download && res.status >= 200 && res.status < 300) this.page = res.url
      return req.download ? { status: res.status, body: '', bytes: res.bytes } : { status: res.status, body: res.body }
    } catch (err) {
      // Un pedido cortado a propósito no es un problema de conexión.
      if (signal?.aborted) throw signal.reason
      if (err instanceof MielError) throw err
      throw new MielError('network', 'No se pudo conectar con MIeL')
    }
  }

  /**
   * Se usa `net.request` y no `fetch` porque respeta el orden de las cabeceras,
   * informa la dirección final después de una redirección y permite declarar
   * el origen de un pedido sin agregar una cabecera que Chrome no manda.
   */
  private send(req: MielRequest, signal?: AbortSignal): Promise<{ status: number; url: string; body: string; bytes: Buffer }> {
    const url = this.baseUrl + req.path
    const headers = chromeRequestHeaders(req, {
      chromeVersion: process.versions.chrome,
      origin: this.baseUrl,
      currentPage: this.page
    })

    return new Promise((resolve, reject) => {
      const request = net.request({
        method: req.method,
        url,
        session: this.ses,
        origin: req.ajax || req.upload ? this.baseUrl : undefined,
        redirect: 'follow',
        useSessionCookies: true
      })
      for (const [name, value] of Object.entries(headers)) request.setHeader(name, value)

      const onAbort = (): void => {
        request.abort()
        fail(signal?.reason)
      }
      const timedOut = (): void => {
        request.abort()
        // El de una entrega llega tal cual a la pantalla, como detalle de por qué no se sabe si llegó.
        fail(req.upload ? new MielError('network', `MIeL no respondió en ${UPLOAD_IDLE_MS / 1000} segundos`) : new Error('MIeL tardó demasiado en responder'))
      }
      // Una entrega puede tardar varios minutos en subir: se corta solo si deja de avanzar.
      let lastProgress = 0
      let timer = setTimeout(timedOut, req.upload ? UPLOAD_IDLE_MS : REQUEST_TIMEOUT_MS)
      const watch = req.upload
        ? setInterval(() => {
            const { current } = request.getUploadProgress()
            if (current === lastProgress) return
            lastProgress = current
            clearTimeout(timer)
            timer = setTimeout(timedOut, UPLOAD_IDLE_MS)
          }, 1000)
        : null
      const fail = (err: unknown): void => {
        clearTimeout(timer)
        if (watch) clearInterval(watch)
        signal?.removeEventListener('abort', onAbort)
        reject(err)
      }
      signal?.addEventListener('abort', onAbort, { once: true })

      let finalUrl = url
      request.on('redirect', (_status, _method, redirectUrl) => {
        finalUrl = redirectUrl
      })
      request.on('response', (response) => {
        const chunks: Buffer[] = []
        response.on('data', (chunk) => {
          chunks.push(chunk)
          // Un archivo grande puede tardar más que el límite: se corta solo si deja de llegar.
          if (req.download) {
            clearTimeout(timer)
            timer = setTimeout(timedOut, REQUEST_TIMEOUT_MS)
          }
        })
        response.on('error', fail)
        response.on('aborted', () => fail(new Error('MIeL cortó la respuesta')))
        response.on('end', () => {
          clearTimeout(timer)
          if (watch) clearInterval(watch)
          signal?.removeEventListener('abort', onAbort)
          const bytes = Buffer.concat(chunks)
          resolve({ status: response.statusCode, url: finalUrl, body: req.download ? '' : bytes.toString('utf8'), bytes })
        })
      })
      request.on('error', fail)
      if (req.upload) request.end(Buffer.from(multipartBody(req.upload)))
      else request.end(req.form ? new URLSearchParams(req.form).toString() : undefined)
    })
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
    this.page = null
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
