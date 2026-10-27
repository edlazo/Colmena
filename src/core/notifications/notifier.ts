import type { AppNotification } from '../../shared/notifications'
import type { AppDatabase } from '../db/database'
import type { NotificationPlanner } from './planner'
import type { AddedNotification, NotificationDraft, NotificationStore } from './store'

/** Lo que se le muestra a la persona: un aviso de Windows (y, con la ventana al frente, uno en la app). */
export interface Shown {
  tipo: AppNotification['tipo']
  titulo: string
  cuerpo: string
  enlace: string | null
  /** Junta varias novedades en un solo aviso. */
  resumen: boolean
}

export interface NotifierOptions {
  db: AppDatabase
  store: NotificationStore
  planner: NotificationPlanner
  show: (notice: Shown) => void
  now?: () => Date
}

/** Si una vuelta trae más que esto, sale un solo aviso con el resumen. */
export const MAX_SEPARATE = 3

/** Desde cuándo la app avisa novedades: lo anterior a instalar esta versión no se avisa. */
const SINCE_KEY = 'notificaciones_desde'

type Listener = () => void

/**
 * Decide cuándo avisar: después de cada vuelta (novedades), cada minuto (entregas que se
 * acercan) y cuando salta el freno. Guarda todo en el historial y nunca repite un aviso.
 */
export class Notifier {
  private readonly db: AppDatabase
  private readonly store: NotificationStore
  private readonly planner: NotificationPlanner
  private readonly show: (notice: Shown) => void
  private readonly now: () => Date
  private readonly listeners = new Set<Listener>()
  /** Los avisos se procesan de a uno: una vuelta y el reloj nunca se pisan. */
  private queue: Promise<unknown> = Promise.resolve()

  constructor(options: NotifierOptions) {
    this.db = options.db
    this.store = options.store
    this.planner = options.planner
    this.show = options.show
    this.now = options.now ?? (() => new Date())
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Después de cada vuelta de sincronización. */
  afterRound(): Promise<void> {
    return this.exclusive(async () => {
      const added = await this.store.add(this.planner.news(await this.since()))
      if (added.length > MAX_SEPARATE) this.show(summary(added))
      else for (const n of added) this.show(shown(n))
      this.changed(added.length)
    })
  }

  /** Cada minuto: los avisos de 3 días, 1 día y 3 horas antes de una entrega. */
  tick(): Promise<void> {
    return this.exclusive(async () => {
      const added = await this.store.add(this.planner.dueSoon())
      for (const n of added) this.show(shown(n))
      this.changed(added.length)
    })
  }

  /** Cuando salta el freno de emergencia. `since` es desde cuándo está detenido (ISO). */
  brakeTripped(motivo: string, since: string): Promise<void> {
    return this.exclusive(async () => {
      const added = await this.store.add([
        { clave: `freno:${since}`, tipo: 'freno', titulo: 'Sincronización detenida', cuerpo: motivo, enlace: null }
      ])
      for (const n of added) this.show(shown(n))
      this.changed(added.length)
    })
  }

  /** "Entrega registrada": una entrega hecha desde Colmena ya figura en MIeL. */
  registered(entrega: { comisionId: string; practicaId: string; fecha: string; numero: number | null }): Promise<void> {
    return this.exclusive(async () => {
      const { comisionId, practicaId } = entrega
      const found = this.db.get<{ practica: string | null; materia: string | null }>(
        `SELECT p.nombre AS practica, c.nombre AS materia
         FROM comisiones c LEFT JOIN practicas p ON p.comision_id = c.id AND p.id = ?
         WHERE c.id = ?`,
        [practicaId, comisionId]
      )
      const cual = found?.practica ? `${found.practica}${entrega.numero ? `, como ${entrega.numero}.ª entrega` : ''}. ` : ''
      const added = await this.store.add([
        {
          clave: `registrada:${comisionId}:${practicaId}:${entrega.fecha}`,
          tipo: 'registrada',
          titulo: 'Entrega registrada',
          cuerpo: `${cual}${found?.materia ? `${found.materia}.` : ''}`.trim(),
          enlace: `/portafolio/entregas/comision/${comisionId}/id/${practicaId}`
        }
      ])
      for (const n of added) this.show(shown(n))
      this.changed(added.length)
    })
  }

  /**
   * "Material cargado": terminó la primera bajada del material de una materia. No es "nuevo": casi
   * todo estaba desde el primer día. Una materia sin archivos no avisa.
   */
  materialLoaded(comisionIds: string[]): Promise<void> {
    return this.exclusive(async () => {
      const drafts: NotificationDraft[] = []
      for (const id of comisionIds) {
        const row = this.db.get<{ materia: string; bajado_el: string | null; total: number; bajados: number }>(
          `SELECT c.nombre AS materia, c.material_bajado_el AS bajado_el, COUNT(m.id) AS total,
             COALESCE(SUM(CASE WHEN m.bajado_de = m.subida || '|' || COALESCE(m.bytes, '') THEN 1 ELSE 0 END), 0) AS bajados
           FROM comisiones c LEFT JOIN material m ON m.comision_id = c.id AND m.tipo = 'archivo'
           WHERE c.id = ?
           GROUP BY c.id`,
          [id]
        )
        if (!row || row.total === 0) continue
        drafts.push({
          clave: `material:${id}:${row.bajado_el}`,
          tipo: 'material',
          titulo: 'Material cargado',
          cuerpo: materialBody(row.materia, row.bajados, row.total),
          enlace: null
        })
      }
      const added = await this.store.add(drafts)
      for (const n of added) this.show(shown(n))
      this.changed(added.length)
    })
  }

  private async since(): Promise<string> {
    const saved = this.db.setting(SINCE_KEY)
    if (saved) return saved
    const now = this.now().toISOString()
    await this.db.write((db) => db.run('INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)', [SINCE_KEY, now]))
    return now
  }

  private changed(added: number): void {
    if (added === 0) return
    for (const listener of this.listeners) listener()
  }

  private exclusive(task: () => Promise<void>): Promise<void> {
    const run = this.queue.then(task, task)
    this.queue = run.catch(() => undefined)
    return run
  }
}

function shown(n: { tipo: AppNotification['tipo']; titulo: string; cuerpo: string; enlace: string | null }): Shown {
  return { tipo: n.tipo, titulo: n.titulo, cuerpo: n.cuerpo, enlace: n.enlace, resumen: false }
}

/** "Álgebra: 12 archivos.", o cuántos faltan si alguno no se pudo bajar. */
export function materialBody(materia: string, bajados: number, total: number): string {
  const archivos = (n: number) => (n === 1 ? '1 archivo' : `${n} archivos`)
  if (bajados === total) return `${materia}: ${archivos(total)}.`
  const faltan = total - bajados
  return `${materia}: ${bajados} de ${archivos(total)}. ${faltan === 1 ? 'Uno no se pudo bajar' : `${faltan} no se pudieron bajar`}: se reintenta solo.`
}

/** "5 novedades en 3 materias", o en una sola materia, nombrándola. */
export function summary(added: AddedNotification[]): Shown {
  const materias = new Set(added.map((n) => n.materia).filter(Boolean))
  const where = materias.size === 1 ? `en ${[...materias][0]}` : materias.size > 1 ? `en ${materias.size} materias` : ''
  return {
    tipo: 'docente',
    titulo: `${added.length} novedades ${where}`.trim(),
    cuerpo: 'Abrí Colmena para verlas.',
    enlace: null,
    resumen: true
  }
}
