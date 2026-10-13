export interface MielRequest {
  method: 'GET' | 'POST'
  /** Ruta dentro de MIeL, por ejemplo `/principal/interno/`. */
  path: string
  /** Campos de formulario para un POST. */
  form?: Record<string, string>
  /** Las páginas de MIeL piden estos datos con jQuery; se envía igual que el sitio. */
  ajax?: boolean
}

export interface MielResponse {
  status: number
  body: string
}

/**
 * Canal único hacia MIeL. Mantiene las cookies entre peticiones.
 * La implementación real usa el motor de Chrome de Electron; los tests usan una falsa.
 */
export interface MielSession {
  request(req: MielRequest): Promise<MielResponse>
  hasCookies(): Promise<boolean>
  /** Guarda las cookies encriptadas para la próxima vez que se abra la app. */
  persist(): Promise<void>
  /** Borra las cookies de la memoria y del disco. */
  clear(): Promise<void>
}

export type MielErrorKind = 'network' | 'unexpected'

export class MielError extends Error {
  readonly kind: MielErrorKind

  constructor(kind: MielErrorKind, message: string) {
    super(message)
    this.name = 'MielError'
    this.kind = kind
  }
}
