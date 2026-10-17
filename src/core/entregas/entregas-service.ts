import { readFile, stat } from 'node:fs/promises'
import { basename, isAbsolute } from 'node:path'
import {
  MAX_BYTES,
  MAX_MENSAJE,
  type ComprobanteDeEntrega,
  type EnvioDeEntrega,
  type FormularioDeEntrega,
  type PedidoDeEntrega,
  type ResultadoDeEntrega
} from '../../shared/entregas'
import { localStamp } from '../local-time'
import { readAgainIfExpired } from '../miel/pages'
import { MielError } from '../miel/session'
import { buildUpload, type Upload } from '../miel/upload'

export interface EntregasPages {
  deliveryForm(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null>
  deliver(comisionId: string, upload: Upload): Promise<void>
}

/** Lo que se le mandaría a MIeL: los campos del formulario y el archivo, ya revisados. */
export interface EnvioPreparado {
  campos: Record<string, string>
  archivo: { ruta: string; nombre: string; bytes: number }
}

export interface EntregasOptions {
  /** Cómo se mira el archivo en disco; en los tests, uno de mentira. */
  stat?: (ruta: string) => Promise<{ size: number; isFile(): boolean }>
  readFile?: (ruta: string) => Promise<Uint8Array>
  /** Si está prendido el modo simulación. Sin decir nada, lo está: nada sale sin que se apague a propósito. */
  simulation?: () => boolean
  now?: () => Date
}

/** Lo que pide entregar una práctica. Se hace en el momento, fuera de las vueltas de sincronización. */
export class EntregasService {
  private readonly pages: EntregasPages
  private readonly ensureSession: () => Promise<boolean>
  private readonly stat: NonNullable<EntregasOptions['stat']>
  private readonly readFile: NonNullable<EntregasOptions['readFile']>
  private readonly simulation: () => boolean
  private readonly now: () => Date
  /** El último formulario leído de cada práctica (`comisión/práctica`): contra él se revisa lo que pide la ventana. */
  private readonly forms = new Map<string, FormularioDeEntrega>()
  /** Cada confirmación ya pedida, con su resultado: pedirla de nuevo no la vuelve a mandar. */
  private readonly sends = new Map<string, Promise<ResultadoDeEntrega>>()
  /** La entrega que está saliendo, si hay una. */
  private sending: Promise<unknown> | null = null

  constructor(pages: EntregasPages, ensureSession: () => Promise<boolean>, options: EntregasOptions = {}) {
    this.pages = pages
    this.ensureSession = ensureSession
    this.stat = options.stat ?? stat
    this.readFile = options.readFile ?? readFile
    this.simulation = options.simulation ?? (() => true)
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

  /** ¿Hay una entrega saliendo hacia MIeL? */
  get busy(): boolean {
    return this.sending !== null
  }

  /** Termina cuando no queda ninguna entrega saliendo. Al salir de la app se la espera: cortarla deja un archivo a medias. */
  async idle(): Promise<void> {
    while (this.sending) await this.sending.catch(() => {})
  }

  /**
   * Envía la entrega, o la simula si el modo simulación está prendido. Una confirmación sale una
   * sola vez: pedirla de nuevo devuelve el mismo resultado. Mientras sale una, no sale otra.
   * Si falla antes de salir, se rechaza y no se mandó nada; si falla después, no se reintenta.
   */
  send(pedido: PedidoDeEntrega, ruta: string, envio: EnvioDeEntrega): Promise<ResultadoDeEntrega> {
    const repeated = this.sends.get(envio.token)
    if (repeated) return repeated
    if (this.sending) return Promise.reject(new Error('Ya hay una entrega saliendo: esperá a que termine.'))

    const result = this.run(pedido, ruta, envio)
    this.sends.set(envio.token, result)
    this.sending = result
    const done = () => {
      if (this.sending === result) this.sending = null
    }
    result.then(done, done)
    return result
  }

  private async run(pedido: PedidoDeEntrega, ruta: string, envio: EnvioDeEntrega): Promise<ResultadoDeEntrega> {
    // Lo que se confirmó es lo que pasa: si el modo cambió en el medio, se vuelve a confirmar.
    if (envio.simulada !== this.simulation()) throw new Error('El modo simulación cambió mientras confirmabas. Volvé a confirmar la entrega.')
    if (envio.simulada) return { estado: 'enviada', comprobante: await this.simulate(pedido, ruta) }

    const key = `${pedido.comisionId}/${pedido.practicaId}`
    if (!this.forms.has(key)) throw new Error('Primero hay que leer el formulario de entrega de esta práctica.')
    // Como en el navegador, la entrega sale desde la página de la práctica recién abierta: así se
    // revisa contra lo último de MIeL y, si la sesión venció, se vuelve a entrar antes de mandar.
    if (!(await this.form(pedido.comisionId, pedido.practicaId))) throw new Error('MIeL ya no muestra el formulario de entrega de esta práctica.')
    const { campos, archivo } = await this.prepare(pedido, ruta)
    // Se lee entero antes de salir: lo que sube es lo que se revisó, aunque el archivo cambie después.
    const data = await this.readFile(ruta)
    if (data.length !== archivo.bytes) throw new Error('El archivo cambió desde que lo elegiste. Elegilo de nuevo.')

    const comprobante: ComprobanteDeEntrega = { fecha: localStamp(this.now()), archivo: archivo.nombre, bytes: archivo.bytes, simulada: false }
    try {
      await this.pages.deliver(pedido.comisionId, buildUpload(campos, { field: 'archivo', name: archivo.nombre, data }))
    } catch (err) {
      // El freno no la dejó salir: no se mandó nada. Una vez en camino, ya no la corta.
      if (err instanceof MielError && err.kind === 'braked') throw err
      return { estado: 'sinConfirmar', comprobante, detalle: err instanceof Error ? err.message : String(err) }
    }
    return { estado: 'enviada', comprobante }
  }
}
