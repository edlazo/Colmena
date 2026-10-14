import {
  NotLoggedInError,
  UnexpectedPageError,
  type BandejaDeEntrada,
  type Comision,
  type Evento,
  type Practica,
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
 * Las prácticas y el calendario no tienen contador: se revisan unas pocas veces por día.
 */

/** Páginas de MIeL que lee una vuelta. Lo cumple `MielClient`. Con la señal cortada, el pedido se cancela. */
export interface MielPages {
  mainPage(signal?: AbortSignal): Promise<Comision[]>
  inbox(comisionId: string, signal?: AbortSignal): Promise<BandejaDeEntrada>
  forumTopics(comisionId: string, signal?: AbortSignal): Promise<TemaForo[]>
  practicas(comisionId: string, signal?: AbortSignal): Promise<Practica[]>
  calendar(signal?: AbortSignal): Promise<Evento[]>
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
}

/** Dónde se guarda lo leído. Lo cumple `MielStore`. Cada `save` devuelve cuántas novedades encontró. */
export interface SyncStore {
  comisiones(): StoredComision[]
  saveComisiones(list: Comision[]): Promise<string[]>
  saveInbox(comisionId: string, mensajes: BandejaDeEntrada['mensajes'], sinLeer: number): Promise<number>
  saveTopics(comisionId: string, temas: TemaForo[], sinLeer: number): Promise<number>
  savePracticas(comisionId: string, practicas: Practica[]): Promise<number>
  saveEvents(eventos: Evento[]): Promise<number>
  lastFullCheckAt(): Date | null
  recordFullCheck(at: Date): Promise<void>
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

/** Una sección de una materia (o el calendario): se pide su página y se guarda. */
interface Step {
  /** Para informar cuál falló, por ejemplo "foro de Álgebra". */
  label: string
  run: () => Promise<number>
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

  constructor(options: RoundOptions) {
    this.pages = options.pages
    this.store = options.store
    this.ensureSession = options.ensureSession
    this.wait = options.wait ?? abortableWait
    this.random = options.random ?? Math.random
    this.now = options.now ?? (() => new Date())
  }

  /**
   * Corre una vuelta. Si alguna sección falla, sigue con las demás y al final lanza
   * `IncompleteRoundError` con las que no se pudieron leer.
   */
  async run(signal: AbortSignal): Promise<RoundSummary> {
    const listed = await this.readMainPage(signal)
    // Si se cerró la sesión mientras la página venía en camino, no se guarda nada: la base
    // ya puede estar vacía y lista para otra cuenta. Lo mismo vale antes de cada guardado.
    signal.throwIfAborted()
    await this.store.saveComisiones(listed)
    const counters = new Map(listed.map((c) => [c.id, c.sinLeer]))

    const lastFull = this.store.lastFullCheckAt()
    const full = lastFull === null || this.now().getTime() - lastFull.getTime() >= FULL_CHECK_EVERY

    const step = <T>(label: string, read: () => Promise<T>, save: (page: T) => Promise<number>): Step => ({
      label,
      run: async () => {
        const page = await read()
        signal.throwIfAborted()
        return save(page)
      }
    })

    const steps: Step[] = []
    for (const comision of shuffle(this.store.comisiones(), this.random)) {
      const sinLeer = counters.get(comision.id)
      if (!comision.seguida || sinLeer === undefined) continue

      if (comision.mensajesSinLeer !== sinLeer.mensajes) {
        steps.push(
          step(
            `mensajes de ${comision.nombre}`,
            () => this.pages.inbox(comision.id, signal),
            ({ mensajes }) => this.store.saveInbox(comision.id, mensajes, sinLeer.mensajes)
          )
        )
      }
      if (comision.foroSinLeer !== sinLeer.foro) {
        steps.push(
          step(
            `foro de ${comision.nombre}`,
            () => this.pages.forumTopics(comision.id, signal),
            (temas) => this.store.saveTopics(comision.id, temas, sinLeer.foro)
          )
        )
      }
      if (full || comision.practicasLeidasEl === null) {
        steps.push(
          step(
            `prácticas de ${comision.nombre}`,
            () => this.pages.practicas(comision.id, signal),
            (practicas) => this.store.savePracticas(comision.id, practicas)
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
    const fallidas: string[] = []
    for (const { label, run } of steps) {
      await this.wait(PAGE_WAIT_MS.min + this.random() * (PAGE_WAIT_MS.max - PAGE_WAIT_MS.min), signal)
      signal.throwIfAborted()
      try {
        novedades += await run()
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

    const summary = { paginas: 1 + steps.length, novedades, completa: full }
    if (fallidas.length > 0) throw new IncompleteRoundError(fallidas, summary)
    return summary
  }

  /**
   * La sesión de MIeL vence sola de un día para el otro. Si la página principal no llega,
   * se intenta recuperar la sesión una vez y se vuelve a pedir.
   */
  private async readMainPage(signal: AbortSignal): Promise<Comision[]> {
    try {
      return await this.pages.mainPage(signal)
    } catch (err) {
      if (signal.aborted) throw err
      const maybeExpired = err instanceof NotLoggedInError || err instanceof UnexpectedPageError
      if (!maybeExpired || !(await this.ensureSession())) throw err
      return this.pages.mainPage(signal)
    }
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

function abortableWait(ms: number, signal: AbortSignal): Promise<void> {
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
