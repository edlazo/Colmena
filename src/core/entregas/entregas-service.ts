import { stat } from 'node:fs/promises'
import { basename, isAbsolute } from 'node:path'
import { MAX_BYTES, MAX_MENSAJE, type ComprobanteDeEntrega, type FormularioDeEntrega, type PedidoDeEntrega } from '../../shared/entregas'
import { localStamp } from '../local-time'
import { readAgainIfExpired } from '../miel/pages'

export interface EntregasPages {
  deliveryForm(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null>
}

/** Lo que se le mandaría a MIeL: los campos del formulario y el archivo, ya revisados. */
export interface EnvioPreparado {
  campos: Record<string, string>
  archivo: { ruta: string; nombre: string; bytes: number }
}

export interface EntregasOptions {
  /** Cómo se mira el archivo en disco; en los tests, uno de mentira. */
  stat?: (ruta: string) => Promise<{ size: number; isFile(): boolean }>
  now?: () => Date
}

/** Lo que pide entregar una práctica. Se hace en el momento, fuera de las vueltas de sincronización. */
export class EntregasService {
  private readonly pages: EntregasPages
  private readonly ensureSession: () => Promise<boolean>
  private readonly stat: NonNullable<EntregasOptions['stat']>
  private readonly now: () => Date
  /** El último formulario leído de cada práctica (`comisión/práctica`): contra él se revisa lo que pide la ventana. */
  private readonly forms = new Map<string, FormularioDeEntrega>()

  constructor(pages: EntregasPages, ensureSession: () => Promise<boolean>, options: EntregasOptions = {}) {
    this.pages = pages
    this.ensureSession = ensureSession
    this.stat = options.stat ?? stat
    this.now = options.now ?? (() => new Date())
  }

  /** El formulario de entrega, o `null` si MIeL no lo muestra. Si la sesión venció, vuelve a entrar una sola vez. */
  async form(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null> {
    const form = await readAgainIfExpired(() => this.pages.deliveryForm(comisionId, practicaId), this.ensureSession)
    const key = `${comisionId}/${practicaId}`
    if (form) this.forms.set(key, form)
    else this.forms.delete(key)
    return form
  }

  /**
   * Revisa todo lo que se mandaría: el docente y el grupo contra el formulario leído de MIeL, el
   * mensaje y el archivo en disco. El número de la práctica sale del formulario, no de la ventana.
   */
  async prepare(pedido: PedidoDeEntrega, ruta: string): Promise<EnvioPreparado> {
    const form = this.forms.get(`${pedido.comisionId}/${pedido.practicaId}`)
    if (!form) throw new Error('Primero hay que leer el formulario de entrega de esta práctica.')
    if (!form.docentes.some((d) => d.id === pedido.docente)) throw new Error('El docente elegido no está en el formulario de MIeL.')
    // "Otro grupo" (el 0) pide en MIeL datos que acá no están.
    const grupoValido = pedido.grupo !== null && pedido.grupo !== '0' && form.grupos.some((g) => g.id === pedido.grupo)
    if (form.grupal ? !grupoValido : pedido.grupo !== null) throw new Error('El grupo elegido no está en el formulario de MIeL.')
    if (pedido.mensaje.length > MAX_MENSAJE) throw new Error(`El mensaje pasa los ${MAX_MENSAJE} caracteres.`)

    if (!isAbsolute(ruta)) throw new Error('No se encontró el archivo elegido.')
    const info = await this.stat(ruta).catch(() => null)
    if (!info) throw new Error('No se encontró el archivo elegido: puede que se haya movido o borrado.')
    if (!info.isFile()) throw new Error('Lo elegido no es un archivo.')
    if (info.size === 0) throw new Error('El archivo está vacío.')
    if (info.size > MAX_BYTES) throw new Error('El archivo pasa los 40 MB que acepta MIeL.')

    return {
      campos: {
        codPractica: form.codPractica,
        tutorDestinatario: pedido.docente,
        observaciones: pedido.mensaje,
        // Una casilla marcada sin `value` se manda como "on".
        ...(form.grupal ? { grupal: 'on', grupo: pedido.grupo! } : {})
      },
      archivo: { ruta, nombre: basename(ruta), bytes: info.size }
    }
  }

  /** Modo simulación: hace todos los pasos menos el envío. No se le pide nada a MIeL. */
  async simulate(pedido: PedidoDeEntrega, ruta: string): Promise<ComprobanteDeEntrega> {
    const envio = await this.prepare(pedido, ruta)
    return { fecha: localStamp(this.now()), archivo: envio.archivo.nombre, bytes: envio.archivo.bytes, simulada: true }
  }
}
