import { readFile, stat } from 'node:fs/promises'
import { basename, isAbsolute } from 'node:path'
import {
  MAX_BYTES,
  MAX_MENSAJE,
  type ComprobanteDeEntrega,
  type EntregaEnMiel,
  type EnvioDeEntrega,
  type FormularioDeEntrega,
  type PedidoDeEntrega,
  type ResultadoDeEntrega
} from '../../shared/entregas'
import { localStamp } from '../local-time'
import { readAgainIfExpired, type EntregaHecha, type PasoHistorial, type Practica } from '../miel/pages'
import { MielError } from '../miel/session'
import { buildUpload, type Upload } from '../miel/upload'
import type { EntregaSinConfirmar } from './pendientes'

export interface EntregasPages {
  /** La página de la práctica: su formulario de entrega y cuántas entregas muestra su historial. */
  deliveryPage(comisionId: string, practicaId: string): Promise<{ form: FormularioDeEntrega | null; entregas: number }>
  deliver(comisionId: string, upload: Upload): Promise<void>
  /** Con `manual`, como pedidos del usuario: no cuentan para los límites de la vuelta en curso. */
  practica(comisionId: string, practicaId: string, signal: undefined, manual: true): Promise<PasoHistorial[]>
  practicas(comisionId: string, signal: undefined, manual: true): Promise<Practica[]>
}

/** Donde queda lo que se vuelve a leer de MIeL al comprobar una entrega: lo cumple `MielStore`. */
export interface EntregasStore {
  savePracticas(comisionId: string, practicas: Practica[]): Promise<number>
  savePractica(comisionId: string, practicaId: string, historial: PasoHistorial[]): Promise<number>
}

/** Una entrega que ya figura en MIeL. */
export interface EntregaRegistrada extends EntregaEnMiel {
  comisionId: string
  practicaId: string
}

/** La cuenta para deshacer dura 10 segundos: si la ventana no avisa que terminó, a los 30 se da por terminada. */
const COUNTDOWN_LEASE_MS = 30_000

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
  store?: EntregasStore
  /** Después de guardar una entrega comprobada: recordatorios, pantallas y el aviso "Entrega registrada". */
  onRegistered?: (entrega: EntregaRegistrada) => Promise<void>
  /**
   * Donde se anota cada entrega antes de salir y se borra al confirmarla: si no se confirma, o la
   * app se cierra antes, se sigue buscando después de cada vuelta. Lo cumple `EntregasPendientes`.
   */
  pendientes?: { add(entrega: EntregaSinConfirmar): Promise<void>; remove(entrega: EntregaSinConfirmar): Promise<void> }
}

/** Lo que pide entregar una práctica. Se hace en el momento, fuera de las vueltas de sincronización. */
export class EntregasService {
  private readonly pages: EntregasPages
  private readonly ensureSession: () => Promise<boolean>
  private readonly stat: NonNullable<EntregasOptions['stat']>
  private readonly readFile: NonNullable<EntregasOptions['readFile']>
  private readonly simulation: () => boolean
  private readonly now: () => Date
  private readonly store: EntregasStore | null
  private readonly onRegistered: (entrega: EntregaRegistrada) => Promise<void>
  private readonly pendientes: NonNullable<EntregasOptions['pendientes']>
  /** Cuántas entregas mostraba cada práctica al leer su formulario: una más después de enviar es la nueva. */
  private readonly deliveredBefore = new Map<string, number>()
  /** El último formulario leído de cada práctica (`comisión/práctica`): contra él se revisa lo que pide la ventana. */
  private readonly forms = new Map<string, FormularioDeEntrega>()
  /** Cada confirmación ya pedida, con su resultado: pedirla de nuevo no la vuelve a mandar. */
  private readonly sends = new Map<string, Promise<ResultadoDeEntrega>>()
  /** La entrega que está saliendo, si hay una. */
  private sending: Promise<unknown> | null = null
  /** El archivo subiendo a MIeL, si hay uno: es lo único que no se puede cortar. */
  private uploading: Promise<unknown> | null = null
  /** La app se está cerrando: ya no sale ninguna subida. */
  private closing = false
  /** Hasta cuándo dura la cuenta para deshacer que avisó la ventana (ms). */
  private countdownUntil = 0

  constructor(pages: EntregasPages, ensureSession: () => Promise<boolean>, options: EntregasOptions = {}) {
    this.pages = pages
    this.ensureSession = ensureSession
    this.stat = options.stat ?? stat
    this.readFile = options.readFile ?? readFile
    this.simulation = options.simulation ?? (() => true)
    this.now = options.now ?? (() => new Date())
    this.store = options.store ?? null
    this.onRegistered = options.onRegistered ?? (async () => {})
    this.pendientes = options.pendientes ?? { add: async () => {}, remove: async () => {} }
  }

  /** El formulario de entrega, o `null` si MIeL no lo muestra. Si la sesión venció, vuelve a entrar una sola vez. */
  async form(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null> {
    const { form, entregas } = await readAgainIfExpired(() => this.pages.deliveryPage(comisionId, practicaId), this.ensureSession)
    const key = `${comisionId}/${practicaId}`
    if (form) this.forms.set(key, form)
    else this.forms.delete(key)
    this.deliveredBefore.set(key, entregas)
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

  /**
   * La cuenta para deshacer vive en la ventana: avisa cuándo empieza y cuándo termina. Si la
   * ventana se cae sin avisar, deja de contar sola al rato, para no trabar nada para siempre.
   */
  countdown(on: boolean): void {
    this.countdownUntil = on ? this.now().getTime() + COUNTDOWN_LEASE_MS : 0
  }

  /** ¿Hay una entrega en curso, en la cuenta para deshacer o saliendo? Mientras tanto no se instala una actualización. */
  get inProgress(): boolean {
    return this.busy || this.now().getTime() < this.countdownUntil
  }

  /**
   * Al salir de la app: termina cuando no queda ningún archivo subiendo, porque cortarlo lo deja a
   * medias. La comprobación posterior no se espera, y desde acá no sale ninguna subida más.
   */
  async idle(): Promise<void> {
    this.closing = true
    while (this.uploading) await this.uploading.catch(() => {})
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
    if (envio.simulada) return { estado: 'simulada', comprobante: await this.simulate(pedido, ruta) }

    const key = `${pedido.comisionId}/${pedido.practicaId}`
    if (!this.forms.has(key)) throw new Error('Primero hay que leer el formulario de entrega de esta práctica.')
    // Como en el navegador, la entrega sale desde la página de la práctica recién abierta: así se
    // revisa contra lo último de MIeL y, si la sesión venció, se vuelve a entrar antes de mandar.
    if (!(await this.form(pedido.comisionId, pedido.practicaId))) throw new Error('MIeL ya no muestra el formulario de entrega de esta práctica.')
    const { campos, archivo } = await this.prepare(pedido, ruta)
    // Se lee entero antes de salir: lo que sube es lo que se revisó, aunque el archivo cambie después.
    const data = await this.readFile(ruta)
    if (data.length !== archivo.bytes) throw new Error('El archivo cambió desde que lo elegiste. Elegilo de nuevo.')

    const sentAt = this.now()
    const comprobante: ComprobanteDeEntrega = { fecha: localStamp(sentAt), archivo: archivo.nombre, bytes: archivo.bytes, simulada: false }
    const before = this.deliveredBefore.get(key) ?? 0
    let failed: string | null = null
    // Se anota antes de salir: si la app se cierra o se cae antes de comprobarla, se sigue buscando
    // igual. Si no se puede anotar, no sale.
    const pendiente = { comisionId: pedido.comisionId, practicaId: pedido.practicaId, archivo: archivo.nombre, entregasAntes: before, enviadaEl: sentAt.toISOString() }
    await this.pendientes.add(pendiente)
    const forget = () => this.pendientes.remove(pendiente).catch(() => {})
    if (this.closing) {
      await forget()
      throw new Error('Colmena se está cerrando: no se envió nada.')
    }
    const upload = this.pages.deliver(pedido.comisionId, buildUpload(campos, { field: 'archivo', name: archivo.nombre, data }))
    this.uploading = upload
    try {
      await upload
    } catch (err) {
      // El freno no la dejó salir: no se mandó nada. Una vez en camino, ya no la corta.
      if (err instanceof MielError && err.kind === 'braked') {
        await forget()
        throw err
      }
      failed = message(err)
    } finally {
      this.uploading = null
    }

    // La respuesta de MIeL no prueba nada: se vuelve a leer la práctica. Aunque la respuesta haya
    // fallado, si MIeL ya contesta puede que la entrega figure igual.
    let detalle: string
    try {
      const enMiel = await this.check(pedido.comisionId, pedido.practicaId, before, archivo.nombre)
      if (enMiel) {
        await forget()
        return { estado: 'registrada', comprobante, enMiel }
      }
      detalle = failed ?? 'MIeL recibió el archivo, pero la entrega todavía no figura en la práctica'
    } catch (err) {
      detalle = failed ?? `MIeL recibió el archivo, pero no se pudo comprobar que figure: ${message(err)}`
    }
    // Queda anotada: se sigue buscando después de cada vuelta.
    return { estado: 'sinConfirmar', comprobante, detalle }
  }

  /**
   * Comprueba en MIeL que la práctica muestre una entrega más que antes de enviar, con el mismo archivo. Si está, guarda
   * la lista de prácticas y el historial, como una vuelta, y avisa. `null` si todavía no figura.
   */
  private async check(comisionId: string, practicaId: string, before: number, archivo: string): Promise<EntregaEnMiel | null> {
    const historial = await readAgainIfExpired(() => this.pages.practica(comisionId, practicaId, undefined, true), this.ensureSession)
    const entregas = historial.filter((paso): paso is EntregaHecha => paso.tipo === 'entrega')
    // El historial va de la más nueva a la más vieja.
    const nueva = entregas.length > before ? entregas[0] : undefined
    if (!nueva) return null
    // En una grupal, la de más puede ser de un compañero: tiene que ser el mismo archivo.
    if (nueva.archivo !== null && !sameFile(nueva.archivo, archivo)) throw new Error(`la entrega nueva que figura es de otro archivo (${nueva.archivo})`)

    const enMiel = { fecha: nueva.fecha, numero: nueva.numero }
    try {
      // La lista primero: el historial se guarda sobre una práctica que ya existe.
      const practicas = await readAgainIfExpired(() => this.pages.practicas(comisionId, undefined, true), this.ensureSession)
      await this.store?.savePracticas(comisionId, practicas)
      await this.store?.savePractica(comisionId, practicaId, historial)
      await this.onRegistered({ comisionId, practicaId, ...enMiel })
    } catch {
      // La entrega ya figura en MIeL. Lo que no se pudo guardar o avisar lo pone al día la próxima vuelta.
    }
    return enMiel
  }
}

/**
 * ¿Es el mismo archivo? Sin contar espacios, signos, tildes ni mayúsculas, por si MIeL lo guarda
 * con otro nombre. shortcut: todavía no se vio cómo nombra MIeL un archivo con espacios o tildes; con
 * la primera entrega real, ajustarlo a lo que muestre.
 */
export function sameFile(enMiel: string, elegido: string): boolean {
  const key = (nombre: string) => nombre.normalize('NFD').toLowerCase().replace(/[^a-z0-9]/g, '')
  return key(enMiel) === key(elegido)
}

function message(err: unknown): string {
  return err instanceof Error ? err.message : String(err)
}
