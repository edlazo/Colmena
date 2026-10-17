import type { MielRequest, MielResponse, MielSession } from '../miel/session'
import { BrakeError, type Brake } from './brake'

export type RequestResult = 'ok' | 'error' | 'frenada' | 'cortada'

export interface RequestLogEntry {
  hora: Date
  metodo: string
  /** Ruta pedida, sin parámetros. Nunca lleva el formulario: ahí viaja la contraseña. */
  pagina: string
  resultado: RequestResult
  estado: number | null
}

/** Registro local de cada petición. Lo cumple `DatabaseRequestLog`. */
export interface RequestLog {
  add(entry: RequestLogEntry): Promise<void>
}

/**
 * Sesión de MIeL con el freno de emergencia en el medio: toda petición pide permiso al
 * freno antes de salir, le informa cómo le fue y queda anotada en el registro.
 */
export class BrakedSession implements MielSession {
  private readonly inner: MielSession
  private readonly brake: Brake
  private readonly log: RequestLog | null

  constructor(inner: MielSession, brake: Brake, log: RequestLog | null = null) {
    this.inner = inner
    this.brake = brake
    this.log = log
  }

  async request(req: MielRequest, signal?: AbortSignal): Promise<MielResponse> {
    // La señal se toma antes de pedir permiso: si el freno salta mientras tanto, queda cortada.
    const brakeSignal = this.brake.signal
    try {
      await this.brake.admit(req)
      brakeSignal.throwIfAborted()
    } catch (err) {
      await this.note(req, 'frenada', null)
      throw err
    }

    // Una entrega pide permiso como todas, pero una vez en camino el freno ya no la corta.
    const cuttable = req.upload ? [] : [brakeSignal]
    const signals = signal ? [signal, ...cuttable] : cuttable
    const combined = signals.length > 0 ? AbortSignal.any(signals) : undefined
    try {
      combined?.throwIfAborted()
      const res = await this.inner.request(req, combined)
      await this.brake.record({ status: res.status })
      await this.note(req, res.status < 400 ? 'ok' : 'error', res.status)
      return res
    } catch (err) {
      if (brakeSignal.aborted && !req.upload) {
        await this.note(req, 'cortada', null)
        throw brakeSignal.reason instanceof BrakeError ? brakeSignal.reason : new BrakeError('Freno de emergencia activado')
      }
      if (signal?.aborted) {
        await this.note(req, 'cortada', null)
        throw err
      }
      await this.brake.record({ failed: true })
      await this.note(req, 'error', null)
      throw err
    }
  }

  currentPage(): string | null {
    return this.inner.currentPage()
  }

  hasCookies(): Promise<boolean> {
    return this.inner.hasCookies()
  }

  persist(): Promise<void> {
    return this.inner.persist()
  }

  clear(): Promise<void> {
    return this.inner.clear()
  }

  /** Un registro que no se puede guardar no frena la petición. */
  private async note(req: MielRequest, resultado: RequestResult, estado: number | null): Promise<void> {
    try {
      await this.log?.add({
        hora: new Date(),
        metodo: req.method,
        pagina: req.path.split('?')[0] ?? req.path,
        resultado,
        estado
      })
    } catch {
      // El registro es para revisar después; no cambia lo que pasa con la petición.
    }
  }
}
