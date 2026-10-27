import type { Upload } from './upload'

export interface MielRequest {
  method: 'GET' | 'POST'
  /** Ruta dentro de MIeL, por ejemplo `/principal/interno/`. */
  path: string
  /** Campos de formulario para un POST. */
  form?: Record<string, string>
  /**
   * Pedido que en el sitio hace el JavaScript de la página (jQuery) y no una navegación.
   * `json` cuando el sitio espera JSON; `any` cuando no declara qué espera.
   */
  ajax?: 'json' | 'any'
  /**
   * Lo pidió el usuario (por ejemplo, para entregar), no la sincronización: no cuenta para los
   * límites de la vuelta en curso, sí para los del día.
   */
  manual?: boolean
  /**
   * Un formulario con archivo, enviado como lo envía el navegador (una entrega). Una vez que
   * sale, ni el freno ni salir de la app lo cortan: un archivo a medio subir no se sabe cómo
   * queda en MIeL.
   */
  upload?: Upload
  /**
   * Bajar un archivo, como al tocar su enlace en el navegador: la respuesta trae los bytes en
   * `bytes` y la página abierta sigue siendo la misma.
   */
  download?: boolean
  /** Una descarga de la primera bajada del material de una materia: el freno la cuenta aparte. */
  firstDownload?: boolean
}

export interface MielResponse {
  status: number
  /** Vacío en una descarga. */
  body: string
  /** Solo en una descarga. */
  bytes?: Uint8Array
}

/**
 * Canal único hacia MIeL. Se comporta como una pestaña del navegador: mantiene
 * las cookies y recuerda qué página está abierta.
 * La implementación real usa el motor de Chrome de Electron; los tests usan una falsa.
 */
export interface MielSession {
  /** Si `signal` se corta, el pedido se cancela y la promesa se rechaza con su motivo. */
  request(req: MielRequest, signal?: AbortSignal): Promise<MielResponse>
  /** Dirección de la página abierta, o `null` si todavía no se abrió ninguna. */
  currentPage(): string | null
  hasCookies(): Promise<boolean>
  /** Guarda las cookies encriptadas para la próxima vez que se abra la app. */
  persist(): Promise<void>
  /** Borra las cookies de la memoria y del disco, y cierra la página abierta. */
  clear(): Promise<void>
}

/** `braked`: el freno de emergencia no dejó salir la petición. */
export type MielErrorKind = 'network' | 'unexpected' | 'braked'

export class MielError extends Error {
  readonly kind: MielErrorKind

  constructor(kind: MielErrorKind, message: string) {
    super(message)
    this.name = 'MielError'
    this.kind = kind
  }
}
