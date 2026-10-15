import type {
  EventoDeMateria,
  MateriaDetalle,
  MateriaResumen,
  MensajeDeMateria,
  PasoDePractica,
  PracticaDeMateria,
  PublicacionDeMateria,
  RecordatorioDeMateria
} from '../../shared/materias'
import type { AppDatabase } from '../db/database'
import { localStamp } from '../local-time'
import { isTeacher } from '../miel/pages'

type Listener = () => void

type ComisionRow = { id: string; nombre: string; codigo: string; comision: string; seguida: number }

type HistorialRow = {
  practica_id: string
  tipo: 'entrega' | 'correccion'
  fecha: string
  numero: number | null
  archivo: string | null
  grupo: string | null
  mensaje: string | null
  estado: string | null
  nota: string | null
  observaciones: string | null
  corrector: string | null
}

/**
 * La pantalla de materias: la lista con el interruptor para seguir cada una y todo lo que la
 * app guardó de una materia. Avisa cuando cambian los datos, para que la interfaz los vuelva a pedir.
 */
export class MateriasService {
  private readonly db: AppDatabase
  private readonly now: () => Date
  private readonly listeners = new Set<Listener>()

  constructor(db: AppDatabase, now: () => Date = () => new Date()) {
    this.db = db
    this.now = now
  }

  list(): MateriaResumen[] {
    return this.summaries(null)
  }

  /** `null` si la comisión ya no está, por ejemplo porque terminó el cuatrimestre. */
  get(id: string): MateriaDetalle | null {
    const [summary] = this.summaries(id)
    if (!summary) return null
    return {
      ...summary,
      practicas: this.practicas(id),
      mensajes: this.mensajes(id),
      publicaciones: this.publicaciones(id),
      eventos: this.db.all<EventoDeMateria>(
        'SELECT fecha, nombre, lugar, horario FROM eventos WHERE comision_id = ? ORDER BY fecha, horario',
        [id]
      ),
      recordatorios: this.db.all<RecordatorioDeMateria>(
        `SELECT id, titulo, vence, estado, practica_id AS practicaId, formato FROM recordatorios WHERE comision_id = ? AND estado <> 'descartado' ORDER BY vence`,
        [id]
      )
    }
  }

  /**
   * Sigue o deja de seguir una materia. Al volver a seguirla, lo que tenga en ese momento
   * cuenta como punto de partida, igual que la primera vez: no llueven avisos de lo viejo.
   */
  async follow(id: string, seguida: boolean): Promise<MateriaResumen[]> {
    await this.db.write((db) => {
      db.run(
        `UPDATE comisiones
         SET seguida = ?1,
             mensajes_sin_leer = CASE WHEN ?1 THEN NULL ELSE mensajes_sin_leer END,
             foro_sin_leer = CASE WHEN ?1 THEN NULL ELSE foro_sin_leer END,
             practicas_leidas_el = CASE WHEN ?1 THEN NULL ELSE practicas_leidas_el END
         WHERE id = ?2 AND seguida <> ?1`,
        [seguida ? 1 : 0, id]
      )
    })
    this.changed()
    return this.list()
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Se llama cuando cambian los datos por afuera, por ejemplo al terminar una vuelta. */
  changed(): void {
    for (const listener of this.listeners) listener()
  }

  /** Todas las materias, o solo la de `id`, con sus recordatorios pendientes en una sola consulta. */
  private summaries(id: string | null): MateriaResumen[] {
    return this.db
      .all<ComisionRow & { pendientes: number; vence: string | null; titulo: string | null }>(
        // Con MIN(), SQLite toma `titulo` de la misma fila que la fecha más próxima.
        `SELECT c.id, c.nombre, c.codigo, c.comision, c.seguida, COUNT(r.id) AS pendientes, MIN(r.vence) AS vence, r.titulo
         FROM comisiones c
         LEFT JOIN recordatorios r ON r.comision_id = c.id AND r.estado IN ('por_verificar', 'confirmado') AND r.vence > ?1
         WHERE ?2 IS NULL OR c.id = ?2
         GROUP BY c.id ORDER BY c.orden`,
        [localStamp(this.now()), id]
      )
      .map((row) => ({
        id: row.id,
        nombre: row.nombre,
        codigo: row.codigo,
        comision: row.comision,
        seguida: row.seguida === 1,
        pendientes: row.pendientes,
        proxima: row.vence !== null && row.titulo !== null ? { titulo: row.titulo, vence: row.vence } : null
      }))
  }

  private practicas(comisionId: string): PracticaDeMateria[] {
    const pasos = new Map<string, PasoDePractica[]>()
    for (const { practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector } of this.db.all<HistorialRow>(
      'SELECT * FROM practica_historial WHERE comision_id = ? ORDER BY fecha DESC',
      [comisionId]
    )) {
      const paso: PasoDePractica =
        tipo === 'entrega'
          ? { tipo, fecha, numero, archivo, grupo, mensaje }
          : { tipo, fecha, estado, nota, observaciones, corrector }
      pasos.set(practica_id, [...(pasos.get(practica_id) ?? []), paso])
    }

    return this.db
      .all<Omit<PracticaDeMateria, 'historial' | 'enlace'>>(
        `SELECT id, nombre, unidad, tipo, vencimiento, entrega, correccion, estado, nota
         FROM practicas WHERE comision_id = ? ORDER BY rowid`,
        [comisionId]
      )
      .map((p) => ({ ...p, historial: pasos.get(p.id) ?? [], enlace: `/portafolio/entregas/comision/${comisionId}/id/${p.id}` }))
  }

  /** Solo de docentes. Uno sin abrir todavía no tiene rol: casi todos son de docentes, así que se muestra. */
  private mensajes(comisionId: string): MensajeDeMateria[] {
    return this.db
      .all<Omit<MensajeDeMateria, 'enlace'>>(
        'SELECT id, fecha, remitente, rol, asunto, texto FROM mensajes WHERE comision_id = ? ORDER BY fecha DESC, id DESC',
        [comisionId]
      )
      .filter((m) => m.rol === null || isTeacher(m.rol))
      .map((m) => ({ ...m, enlace: `/mensajeria/verEntrada/comision/${comisionId}/pag/1/from/entrada/id/${m.id}` }))
  }

  /** Del foro solo se guardan las publicaciones de docentes. */
  private publicaciones(comisionId: string): PublicacionDeMateria[] {
    return this.db
      .all<Omit<PublicacionDeMateria, 'enlace'> & { tema_id: string }>(
        `SELECT p.id, t.titulo AS tema, p.autor, p.fecha, p.texto, t.id AS tema_id
         FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id
         WHERE t.comision_id = ? ORDER BY p.fecha DESC`,
        [comisionId]
      )
      .map(({ tema_id, ...p }) => ({ ...p, enlace: `/forov2/mensajes/comision/${comisionId}/tema/${tema_id}` }))
  }
}
