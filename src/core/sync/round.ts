import { localStamp } from '../local-time'
import {
  readAgainIfExpired,
  type BandejaDeEntrada,
  type CarpetaMaterial,
  type Comision,
  type Evento,
  type PaginaPrincipal,
  type MensajeCompleto,
  type PasoHistorial,
  type Practica,
  type PublicacionForo,
  type TemaForo
} from '../miel/pages'
import { MielError } from '../miel/session'

/**
 * Una vuelta de sincronización:
 *
 * 1. Abre la página principal y lee los contadores de no leídos de cada materia.
 * 2. Si no cambió nada, termina ahí, con una sola petición.
 * 3. Si cambió algo, entra solo a esa materia y a esa sección.
 * 4. Entre una página y la siguiente espera de 3 a 15 segundos.
 * 5. Recorre las materias en un orden distinto cada vez.
 *
 * Las prácticas y el calendario no tienen contador: se revisan unas pocas veces por día. La lista
 * del material, una vez por día.
 */

/** Páginas de MIeL que lee una vuelta. Lo cumple `MielClient`. Con la señal cortada, el pedido se cancela. */
export interface MielPages {
  mainPage(signal?: AbortSignal): Promise<PaginaPrincipal>
  inbox(comisionId: string, signal?: AbortSignal): Promise<BandejaDeEntrada>
  forumTopics(comisionId: string, signal?: AbortSignal): Promise<TemaForo[]>
  practicas(comisionId: string, signal?: AbortSignal): Promise<Practica[]>
  /** Historial de entregas y correcciones de una práctica. */
  practica(comisionId: string, practicaId: string, signal?: AbortSignal): Promise<PasoHistorial[]>
  calendar(signal?: AbortSignal): Promise<Evento[]>
  material(comisionId: string, signal?: AbortSignal): Promise<CarpetaMaterial[]>
  /** Abre un mensaje: en MIeL queda marcado como leído. */
  message(comisionId: string, mensajeId: string, signal?: AbortSignal): Promise<MensajeCompleto>
  /** Abre un tema del foro: en MIeL queda marcado como leído. */
  topic(comisionId: string, temaId: string, signal?: AbortSignal): Promise<PublicacionForo[]>
}

export interface StoredComision {
  id: string
  nombre: string
  codigo: string
  comision: string
  rol: string
  /** El usuario elige qué comisiones sigue; las demás no se leen. */
  seguida: boolean
  /** Contadores de la página principal la última vez que se leyó cada sección; `null` = nunca. */
  mensajesSinLeer: number | null
  foroSinLeer: number | null
  practicasLeidasEl: string | null
  materialLeidoEl: string | null
}

/** Dónde se guarda lo leído. Lo cumple `MielStore`. Cada `save` devuelve cuántas novedades encontró. */
export interface SyncStore {
  comisiones(): StoredComision[]
  /** También guarda el nombre de la persona, si MIeL lo mostró. */
  saveComisiones(list: Comision[], nombre?: string | null): Promise<string[]>
  saveInbox(comisionId: string, mensajes: BandejaDeEntrada['mensajes'], sinLeer: number): Promise<number>
  saveTopics(comisionId: string, temas: TemaForo[], sinLeer: number): Promise<number>
  savePracticas(comisionId: string, practicas: Practica[]): Promise<number>
  saveMaterial(comisionId: string, carpetas: CarpetaMaterial[]): Promise<number>
  saveEvents(eventos: Evento[]): Promise<number>
  lastFullCheckAt(): Date | null
  recordFullCheck(at: Date): Promise<void>
  /** Mensajes que todavía no se abrieron, sin los de `skip`: los nuevos, o con `previo` los de la primera lectura. */
  pendingMessages(comisionId: string, limit: number, skip?: string[], previo?: boolean): string[]
  /** Guarda el texto y el rol de un mensaje abierto. */
  saveMessage(comisionId: string, mensaje: MensajeCompleto): Promise<number>
  /**
   * Prácticas cuya entrega o corrección cambió desde la última vez que se abrió su detalle, o con
   * `previo` las entregadas o corregidas de la primera lectura que nunca se abrieron. Sin las de `skip`.
   */
  pendingPracticas(comisionId: string, limit: number, skip?: string[], previo?: boolean): string[]
  /** Guarda el historial de una práctica. */
  savePractica(comisionId: string, practicaId: string, historial: PasoHistorial[]): Promise<number>
  /** Temas con publicaciones que la app todavía no leyó, o con `previo` los de la primera lectura que nunca abrió. Sin los de `skip`. */
  pendingTopics(comisionId: string, limit: number, skip?: string[], previo?: boolean): string[]
  /** Guarda las publicaciones de docentes de un tema abierto. Devuelve cuántas son nuevas. */
  saveTopicPosts(comisionId: string, temaId: string, publicaciones: PublicacionForo[]): Promise<number>
}

export interface RoundOptions {
  pages: MielPages
  store: SyncStore
  /** Intenta recuperar la sesión de MIeL. Devuelve si quedó iniciada. */
  ensureSession: () => Promise<boolean>
  /** Espera cortable entre páginas. */
  wait?: (ms: number, signal: AbortSignal) => Promise<void>
  random?: () => number
  now?: () => Date
  /**
   * Comisiones cuya lista de prácticas se lee en esta vuelta aunque no toque la revisión completa:
   * las de entregas sin confirmar, para buscarlas cuanto antes.
   */
  practicasDue?: () => string[]
}

export interface RoundSummary {
  /** Páginas pedidas a MIeL en la vuelta. */
  paginas: number
  /** Mensajes, temas, prácticas y eventos nuevos o con cambios. */
  novedades: number
  /** Si la vuelta incluyó la revisión de prácticas y calendario. */
  completa: boolean
}

const HOUR = 60 * 60_000

/** "Unas pocas veces por día": con vueltas de 07:00 a 23:00 da unas cuatro revisiones. */
const FULL_CHECK_EVERY = 4 * HOUR

/** Entre una página y la siguiente. */
const PAGE_WAIT_MS = { min: 3_000, max: 15_000 }

/**
 * Mensajes, temas y prácticas que se abren como mucho en una vuelta. Los que queden se abren en las
 * siguientes; así una vuelta nunca se acerca al límite de 40 peticiones del freno.
 */
export const MAX_OPENS_PER_ROUND = 10

/**
 * De lo previo (lo que ya estaba en la primera lectura) se abre como mucho esto por vuelta, después
 * de lo nuevo y dentro del mismo tope, solo para buscar plazos. Con unas 40 vueltas por día, el día
 * queda cerca de las 250 peticiones aunque falte mucho por abrir, debajo de las 300 del freno.
 */
export const MAX_PREVIO_PER_ROUND = 4

/**
 * Veces que se intenta abrir un mismo mensaje o tema mientras la app está abierta. Uno que
 * falla siempre (formato distinto, borrado en MIeL) no puede pedirse en todas las vueltas.
 */
export const MAX_OPEN_ATTEMPTS = 3

/** Una página de una materia (o el calendario): se pide y se guarda. */
interface Step {
  /** Para informar cuál falló, por ejemplo "foro de Álgebra". */
  label: string
  run: () => Promise<number>
  /** Páginas que hay que abrir después de esta, por ejemplo los mensajes nuevos de la bandeja. */
  then?: () => Step[]
}

/**
 * Una vuelta que terminó pero no pudo leer algunas secciones. Lo demás quedó guardado;
 * las que fallaron se vuelven a intentar en las vueltas siguientes.
 */
export class IncompleteRoundError extends Error {
  readonly fallidas: string[]
  readonly summary: RoundSummary

  constructor(fallidas: string[], summary: RoundSummary) {
    const cuantas = fallidas.length === 1 ? 'No se pudo leer una sección' : `No se pudieron leer ${fallidas.length} secciones`
    super(`${cuantas}: ${fallidas.join('; ')}`)
    this.name = 'IncompleteRoundError'
    this.fallidas = fallidas
    this.summary = summary
  }
}

export class SyncRound {
  private readonly pages: MielPages
  private readonly store: SyncStore
  private readonly ensureSession: () => Promise<boolean>
  private readonly wait: (ms: number, signal: AbortSignal) => Promise<void>
  private readonly random: () => number
  private readonly now: () => Date
  private readonly practicasDue: () => string[]
  /** Intentos fallidos de abrir cada mensaje (`mensaje:<id>`), tema (`tema:<id>`) o práctica (`practica:<comisión>/<id>`). */
  private readonly openFailures = new Map<string, number>()

  constructor(options: RoundOptions) {
    this.pages = options.pages
    this.store = options.store
    this.ensureSession = options.ensureSession
    this.wait = options.wait ?? abortableWait
    this.random = options.random ?? Math.random
    this.now = options.now ?? (() => new Date())
    this.practicasDue = options.practicasDue ?? (() => [])
  }

  /**
   * Corre una vuelta. Si alguna sección falla, sigue con las demás y al final lanza
   * `IncompleteRoundError` con las que no se pudieron leer.
   */
  async run(signal: AbortSignal): Promise<RoundSummary> {
    const { comisiones: listed, nombre } = await this.readMainPage(signal)
    // Si se cerró la sesión mientras la página venía en camino, no se guarda nada: la base
    // ya puede estar vacía y lista para otra cuenta. Lo mismo vale antes de cada guardado.
    signal.throwIfAborted()
    await this.store.saveComisiones(listed, nombre)
    const counters = new Map(listed.map((c) => [c.id, c.sinLeer]))

    const lastFull = this.store.lastFullCheckAt()
    const full = lastFull === null || this.now().getTime() - lastFull.getTime() >= FULL_CHECK_EVERY
    const practicasDue = new Set(this.practicasDue())
    const today = localStamp(this.now()).slice(0, 10)

    const step = <T>(label: string, read: () => Promise<T>, save: (page: T) => Promise<number>): Step => ({
      label,
      run: async () => {
        const page = await read()
        signal.throwIfAborted()
        return save(page)
      }
    })

    // Abrir un mensaje o un tema lo marca como leído en MIeL. Lo que ya estaba en la primera
    // lectura también se abre, de a poco y después de lo nuevo, para buscar plazos: no es novedad.
    let opensLeft = MAX_OPENS_PER_ROUND
    let previoLeft = MAX_PREVIO_PER_ROUND
    const pick = (pending: (limit: number, skip: string[], previo?: boolean) => string[], skip: string[]): string[] => {
      const fresh = pending(opensLeft, skip)
      const old = pending(Math.min(opensLeft - fresh.length, previoLeft), [...skip, ...fresh], true)
      opensLeft -= fresh.length + old.length
      previoLeft -= old.length
      return [...fresh, ...old]
    }
    const given = (kind: string): string[] =>
      [...this.openFailures]
        .filter(([key, n]) => key.startsWith(`${kind}:`) && n >= MAX_OPEN_ATTEMPTS)
        .map(([key]) => key.slice(kind.length + 1))
    /** Si abrirlo falla por algo que no sea un corte, se anota el intento. */
    const counted = (key: string, inner: Step): Step => ({
      label: inner.label,
      run: async () => {
        try {
          return await inner.run()
        } catch (err) {
          if (!signal.aborted && !(err instanceof MielError && err.kind === 'braked')) {
            this.openFailures.set(key, (this.openFailures.get(key) ?? 0) + 1)
          }
          throw err
        }
      }
    })
    const messageOpens = (comision: StoredComision): Step[] => {
      const ids = pick((n, skip, previo) => this.store.pendingMessages(comision.id, n, skip, previo), given('mensaje'))
      return ids.map((id) =>
        counted(
          `mensaje:${id}`,
          step(
            `mensaje ${id} de ${comision.nombre}`,
            () => this.pages.message(comision.id, id, signal),
            (mensaje) => this.store.saveMessage(comision.id, mensaje)
          )
        )
      )
    }
    const topicOpens = (comision: StoredComision): Step[] => {
      const ids = pick((n, skip, previo) => this.store.pendingTopics(comision.id, n, skip, previo), given('tema'))
      return ids.map((id) =>
        counted(
          `tema:${id}`,
          step(
            `tema ${id} de ${comision.nombre}`,
            () => this.pages.topic(comision.id, id, signal),
            (publicaciones) => this.store.saveTopicPosts(comision.id, id, publicaciones)
          )
        )
      )
    }

    // El detalle de una práctica no marca nada como leído: se abre cuando cambia su entrega o su
    // corrección, y una vez el de las que ya estaban entregadas o corregidas.
    const practicaOpens = (comision: StoredComision): Step[] => {
      const failed = given('practica')
        .filter((key) => key.startsWith(`${comision.id}/`))
        .map((key) => key.slice(comision.id.length + 1))
      const ids = pick((n, skip, previo) => this.store.pendingPracticas(comision.id, n, skip, previo), failed)
      return ids.map((id) =>
        counted(
          `practica:${comision.id}/${id}`,
          step(
            `práctica ${id} de ${comision.nombre}`,
            () => this.pages.practica(comision.id, id, signal),
            (historial) => this.store.savePractica(comision.id, id, historial)
          )
        )
      )
    }

    const steps: Step[] = []
    for (const comision of shuffle(this.store.comisiones(), this.random)) {
      const sinLeer = counters.get(comision.id)
      if (!comision.seguida || sinLeer === undefined) continue

      if (comision.mensajesSinLeer !== sinLeer.mensajes) {
        steps.push({
          ...step(
            `mensajes de ${comision.nombre}`,
            () => this.pages.inbox(comision.id, signal),
            ({ mensajes }) => this.store.saveInbox(comision.id, mensajes, sinLeer.mensajes)
          ),
          then: () => messageOpens(comision)
        })
      } else {
        // Mensajes que quedaron sin abrir en una vuelta anterior.
        steps.push(...messageOpens(comision))
      }
      if (comision.foroSinLeer !== sinLeer.foro) {
        steps.push({
          ...step(
            `foro de ${comision.nombre}`,
            () => this.pages.forumTopics(comision.id, signal),
            (temas) => this.store.saveTopics(comision.id, temas, sinLeer.foro)
          ),
          then: () => topicOpens(comision)
        })
      } else {
        steps.push(...topicOpens(comision))
      }
      if (full || comision.practicasLeidasEl === null || practicasDue.has(comision.id)) {
        steps.push({
          ...step(
            `prácticas de ${comision.nombre}`,
            () => this.pages.practicas(comision.id, signal),
            (practicas) => this.store.savePracticas(comision.id, practicas)
          ),
          then: () => practicaOpens(comision)
        })
      } else {
        steps.push(...practicaOpens(comision))
      }
      if (comision.materialLeidoEl === null || localStamp(new Date(comision.materialLeidoEl)).slice(0, 10) !== today) {
        steps.push(
          step(
            `material de ${comision.nombre}`,
            () => this.pages.material(comision.id, signal),
            (carpetas) => this.store.saveMaterial(comision.id, carpetas)
          )
        )
      }
    }
    if (full) {
      steps.push(
        step(
          'calendario',
          () => this.pages.calendar(signal),
          (eventos) => this.store.saveEvents(eventos)
        )
      )
    }

    let novedades = 0
    let paginas = 1
    const fallidas: string[] = []
    const queue = [...steps]
    for (let next = queue.shift(); next; next = queue.shift()) {
      const { label, run, then } = next
      await this.wait(PAGE_WAIT_MS.min + this.random() * (PAGE_WAIT_MS.max - PAGE_WAIT_MS.min), signal)
      signal.throwIfAborted()
      paginas++
      try {
        novedades += await run()
        // Lo que se abre a partir de esta página va enseguida, como haría una persona.
        if (then) queue.unshift(...then())
      } catch (err) {
        // Un corte o el freno de emergencia frenan toda la vuelta; cualquier otro error
        // afecta solo a esa sección.
        if (signal.aborted || (err instanceof MielError && err.kind === 'braked')) throw err
        fallidas.push(`${label} (${err instanceof Error ? err.message : String(err)})`)
      }
    }

    signal.throwIfAborted()
    // La revisión completa se anota aunque falle alguna sección: si no, las prácticas y el
    // calendario de todas las materias se volverían a pedir en cada vuelta.
    if (full) await this.store.recordFullCheck(this.now())

    const summary = { paginas, novedades, completa: full }
    if (fallidas.length > 0) throw new IncompleteRoundError(fallidas, summary)
    return summary
  }

  /**
   * La sesión de MIeL vence sola de un día para el otro. Si la página principal no llega,
   * se intenta recuperar la sesión una vez y se vuelve a pedir.
   */
  private async readMainPage(signal: AbortSignal): Promise<PaginaPrincipal> {
    return readAgainIfExpired(() => this.pages.mainPage(signal), this.ensureSession, signal)
  }
}

function shuffle<T>(items: T[], random: () => number): T[] {
  const result = [...items]
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1))
    ;[result[i], result[j]] = [result[j]!, result[i]!]
  }
  return result
}

/** Espera `ms`; si la señal se corta, termina enseguida con su motivo. */
export function abortableWait(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) return reject(signal.reason)
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort)
      resolve()
    }, ms)
    const onAbort = (): void => {
      clearTimeout(timer)
      reject(signal.reason)
    }
    signal.addEventListener('abort', onAbort, { once: true })
  })
}
