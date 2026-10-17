import type { AppNotification } from '../../shared/notifications'
import type { AppDatabase } from '../db/database'
import type { NotificationPlanner } from './planner'
import type { AddedNotification, NotificationStore } from './store'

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
