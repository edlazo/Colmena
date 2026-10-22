import { localStamp } from '../local-time'
import { isTeacher } from '../miel/pages'
import { findDeadlines, mentionsDeadline, type FoundDeadline } from '../reminders/dates'
import type { AppDatabase, Writer } from './database'

export type ReminderState = 'por_verificar' | 'confirmado' | 'entregado' | 'descartado' | 'vencido'

export interface ManualReminder {
  titulo: string
  /** `aaaa-mm-ddThh:mm`, hora local. */
  vence: string
  comisionId?: string | null
  practicaId?: string | null
  formato?: string | null
  notas?: string | null
}

export type ReminderChanges = Partial<Pick<ManualReminder, 'titulo' | 'vence' | 'formato' | 'notas'>>

type SourceType = 'mensaje' | 'foro' | 'practica' | 'evento' | 'correccion'

/** Un plazo encontrado en lo que se leyó de MIeL. */
interface Candidate {
  tipo: SourceType
  fuenteId: string
  comisionId: string | null
  practicaId: string | null
  titulo: string
  enlace: string
  plazo: FoundDeadline
}

/**
 * Última entrega de la práctica `p`, comparable con la fecha de una corrección (`aaaa-mm-ddThh:mm:ss`).
 * La del historial tiene hora. Si todavía no se abrió el detalle se usa la de la lista, que
 * puede traer solo el día: cuenta como hecha al final de ese día. Un texto que no es una fecha
 * queda por encima de cualquier fecha, o sea como entregada.
 */
const LAST_DELIVERY = `COALESCE(
  (SELECT MAX(h.fecha) FROM practica_historial h WHERE h.comision_id = p.comision_id AND h.practica_id = p.id AND h.tipo = 'entrega'),
  CASE WHEN p.entrega GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' THEN p.entrega || 'T23:59:59' ELSE p.entrega END)`

/** Días que se buscan hacia atrás para unir una prórroga sin fecha anterior con su recordatorio. */
const POSTPONE_WINDOW_DAYS = 21

/**
 * Recordatorios: los que crea el usuario y los que se detectan en MIeL, en una sola lista.
 *
 * - Los detectados nacen "por verificar"; confirmarlos o editarlos los pasa a confirmado.
 * - Los creados a mano nacen confirmados.
 * - Un confirmado queda entregado cuando MIeL muestra la entrega, o vencido si pasa la fecha.
 * - Una sincronización nunca pisa lo que el usuario editó: solo agrega fuentes o propone fechas.
 */
export class ReminderStore {
  private readonly db: AppDatabase
  private readonly now: () => Date
  private readonly listeners = new Set<() => void>()

  constructor(db: AppDatabase, now: () => Date = () => new Date()) {
    this.db = db
    this.now = now
  }

  /**
   * Avisa cuando la persona carga o cambia un recordatorio, ya guardado (Google Calendar lo toma
   * enseguida). Lo que cambia una vuelta no avisa: después de cada vuelta ya se sincroniza.
   */
  onChange(listener: () => void): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Guarda un cambio de la persona y avisa. */
  private async change<T>(write: (db: Writer) => T): Promise<T> {
    const result = await this.db.write(write)
    for (const listener of this.listeners) listener()
    return result
  }

  /**
   * Se llama después de cada vuelta: crea los recordatorios de lo nuevo, propone los cambios
   * de fecha y actualiza estados. Devuelve cuántos recordatorios nuevos creó.
   */
  refresh(): Promise<number> {
    return this.db.write((db) => {
      const now = localStamp(this.now())
      let created = 0
      for (const c of this.candidates(db)) {
        if (c.plazo.vence < now || this.processed(db, c)) continue
        if (this.apply(db, c, now)) created++
      }

      db.run(
        `UPDATE recordatorios SET estado = 'entregado', cambio_el = ?
         WHERE estado IN ('por_verificar', 'confirmado', 'vencido') AND practica_id IS NOT NULL
           AND EXISTS (SELECT 1 FROM practicas p
                       WHERE p.comision_id = recordatorios.comision_id AND p.id = recordatorios.practica_id AND p.entrega IS NOT NULL
                         -- Si el plazo salió de una corrección, cuenta solo una entrega posterior a ella.
                         AND NOT EXISTS (SELECT 1 FROM recordatorio_fuentes f
                                         WHERE f.recordatorio_id = recordatorios.id AND f.tipo = 'correccion'
                                           AND f.fuente_id >= p.comision_id || '/' || p.id || '/' || ${LAST_DELIVERY}))`,
        [now]
      )
      db.run(`UPDATE recordatorios SET estado = 'vencido', cambio_el = ? WHERE estado = 'confirmado' AND vence < ?`, [now, now])
      return created
    })
  }

  /** Recordatorio creado a mano: nace confirmado. Devuelve su número. */
  createManual(reminder: ManualReminder): Promise<number> {
    return this.change((db) => {
      const now = localStamp(this.now())
      db.run(
        `INSERT INTO recordatorios (origen, estado, titulo, vence, comision_id, practica_id, formato, notas, creado_el, cambio_el)
         VALUES ('manual', 'confirmado', ?, ?, ?, ?, ?, ?, ?, ?)`,
        [reminder.titulo, reminder.vence, reminder.comisionId ?? null, reminder.practicaId ?? null, reminder.formato ?? null, reminder.notas ?? null, now, now]
      )
      return Number(db.get<{ id: number }>('SELECT last_insert_rowid() AS id')?.id)
    })
  }

  /** Editar un recordatorio por verificar también lo confirma; uno vencido con una fecha nueva por delante vuelve a estar confirmado. */
  edit(id: number, changes: ReminderChanges): Promise<void> {
    return this.change((db) => {
      // Solo estos campos: los nombres van dentro del SQL y no pueden venir de afuera.
      for (const field of ['titulo', 'vence', 'formato', 'notas'] as const) {
        const value = changes[field]
        if (value !== undefined) db.run(`UPDATE recordatorios SET ${field} = ? WHERE id = ?`, [value, id])
      }
      db.run(
        `UPDATE recordatorios
         SET estado = CASE WHEN estado = 'por_verificar' OR (estado = 'vencido' AND vence >= ?1) THEN 'confirmado' ELSE estado END, cambio_el = ?1
         WHERE id = ?2`,
        [localStamp(this.now()), id]
      )
    })
  }

  confirm(id: number): Promise<void> {
    return this.move(id, ['por_verificar'], 'confirmado')
  }

  /** Uno vencido también: es la forma de sacarlo de la lista si ya no importa. */
  discard(id: number): Promise<void> {
    return this.move(id, ['por_verificar', 'confirmado', 'vencido'], 'descartado')
  }

  /** "Lo entregó otro compañero": queda entregado sin enviar nada. */
  markDelivered(id: number): Promise<void> {
    return this.move(id, ['por_verificar', 'confirmado', 'vencido'], 'entregado')
  }

  /** "Volver a activar" uno descartado o dado por entregado por error: queda confirmado, o vencido si la fecha ya pasó. */
  restore(id: number): Promise<void> {
    return this.change((db) => {
      db.run(
        `UPDATE recordatorios SET estado = CASE WHEN vence < ?1 THEN 'vencido' ELSE 'confirmado' END, cambio_el = ?1
         WHERE id = ?2 AND estado IN ('descartado', 'entregado')`,
        [localStamp(this.now()), id]
      )
    })
  }

  /** Acepta la fecha nueva de una prórroga. Si estaba vencido, vuelve a quedar confirmado. */
  acceptProposal(id: number): Promise<void> {
    return this.change((db) => {
      db.run(
        `UPDATE recordatorios
         SET vence = propuesta_vence, propuesta_vence = NULL, propuesta_frase = NULL, cambio_el = ?,
             estado = CASE estado WHEN 'vencido' THEN 'confirmado' ELSE estado END
         WHERE id = ? AND propuesta_vence IS NOT NULL`,
        [localStamp(this.now()), id]
      )
    })
  }

  rejectProposal(id: number): Promise<void> {
    return this.change((db) => {
      db.run('UPDATE recordatorios SET propuesta_vence = NULL, propuesta_frase = NULL, cambio_el = ? WHERE id = ?', [
        localStamp(this.now()),
        id
      ])
    })
  }

  private move(id: number, from: ReminderState[], to: ReminderState): Promise<void> {
    return this.change((db) => {
      db.run(`UPDATE recordatorios SET estado = ?, cambio_el = ? WHERE id = ? AND estado IN (${from.map(() => '?').join(', ')})`, [
        to,
        localStamp(this.now()),
        id,
        ...from
      ])
    })
  }

  /** Plazos en los mensajes y publicaciones de docentes, las prácticas, sus correcciones y el calendario. */
  private candidates(db: Writer): Candidate[] {
    const list: Candidate[] = []
    const fromText = (base: Omit<Candidate, 'plazo'>, texto: string, escrito: string) => {
      for (const plazo of findDeadlines(texto, new Date(escrito))) list.push({ ...base, plazo })
    }

    for (const m of db.all<{ id: string; comision_id: string; asunto: string; fecha: string; texto: string; rol: string | null }>(
      'SELECT id, comision_id, asunto, fecha, texto, rol FROM mensajes WHERE texto IS NOT NULL'
    )) {
      if (!isTeacher(m.rol ?? '')) continue
      const enlace = `/mensajeria/verEntrada/comision/${m.comision_id}/pag/1/from/entrada/id/${m.id}`
      fromText({ tipo: 'mensaje', fuenteId: m.id, comisionId: m.comision_id, practicaId: null, titulo: m.asunto, enlace }, m.texto, m.fecha)
    }

    // Del foro solo se guardan publicaciones de docentes.
    for (const p of db.all<{ id: string; texto: string; fecha: string; titulo: string; tema_id: string; comision_id: string }>(
      `SELECT p.id, p.texto, p.fecha, t.titulo, t.id AS tema_id, t.comision_id
       FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id`
    )) {
      const enlace = `/forov2/mensajes/comision/${p.comision_id}/tema/${p.tema_id}`
      fromText({ tipo: 'foro', fuenteId: p.id, comisionId: p.comision_id, practicaId: null, titulo: p.titulo, enlace }, p.texto, p.fecha)
    }

    for (const p of db.all<{ id: string; comision_id: string; nombre: string; vencimiento: string }>(
      'SELECT id, comision_id, nombre, vencimiento FROM practicas WHERE vencimiento IS NOT NULL'
    )) {
      // shortcut: un vencimiento que MIeL no escribe como fecha se ignora; revisar cuando haya una muestra con vencimientos.
      if (!/^\d{4}-\d{2}-\d{2}/.test(p.vencimiento)) continue
      list.push({
        tipo: 'practica',
        fuenteId: p.id,
        comisionId: p.comision_id,
        practicaId: p.id,
        titulo: p.nombre,
        enlace: `/portafolio/entregas/comision/${p.comision_id}/id/${p.id}`,
        plazo: deadline(p.vencimiento.slice(0, 10), p.vencimiento.slice(11, 16), `Vencimiento en MIeL: ${p.vencimiento}`)
      })
    }

    // Una corrección puede pedir volver a entregar: el plazo queda enlazado a su práctica.
    for (const h of db.all<{ comision_id: string; practica_id: string; fecha: string; observaciones: string; nombre: string }>(
      `SELECT h.comision_id, h.practica_id, h.fecha, h.observaciones, p.nombre
       FROM practica_historial h JOIN practicas p ON p.comision_id = h.comision_id AND p.id = h.practica_id
       WHERE h.tipo = 'correccion' AND h.observaciones IS NOT NULL`
    )) {
      fromText(
        {
          tipo: 'correccion',
          // Con la fecha al final: se compara con la de la entrega para saber si ya se volvió a entregar.
          fuenteId: `${h.comision_id}/${h.practica_id}/${h.fecha}`,
          comisionId: h.comision_id,
          practicaId: h.practica_id,
          titulo: h.nombre,
          enlace: `/portafolio/entregas/comision/${h.comision_id}/id/${h.practica_id}`
        },
        h.observaciones,
        h.fecha
      )
    }

    for (const e of db.all<{ id: number; comision_id: string | null; nombre: string; fecha: string; horario: string }>(
      'SELECT id, comision_id, nombre, fecha, horario FROM eventos'
    )) {
      // El calendario también tiene clases, consultas y feriados: solo cuentan entregas y exámenes.
      if (!mentionsDeadline(e.nombre)) continue
      list.push({
        tipo: 'evento',
        fuenteId: String(e.id),
        comisionId: e.comision_id,
        practicaId: null,
        titulo: e.nombre,
        enlace: '/calendario/calendario/',
        plazo: deadline(e.fecha, /^\d{1,2}:\d{2}/.exec(e.horario)?.[0] ?? '', `Evento del calendario: ${e.nombre}`)
      })
    }
    return list
  }

  /** Cada frase de cada fuente se procesa una sola vez, aunque el usuario después descarte o edite. */
  private processed(db: Writer, c: Candidate): boolean {
    return Boolean(
      db.get('SELECT 1 FROM recordatorio_fuentes WHERE tipo = ? AND fuente_id = ? AND frase = ?', [c.tipo, c.fuenteId, c.plazo.frase])
    )
  }

  /** Une el plazo a un recordatorio que ya existe, propone un cambio de fecha o crea uno nuevo. */
  private apply(db: Writer, c: Candidate, now: string): boolean {
    const day = c.plazo.vence.slice(0, 10)
    const active = `estado IN ('por_verificar', 'confirmado', 'vencido') AND comision_id IS ?`

    // Un cambio de fecha (prórroga en un texto, o el vencimiento de una práctica que cambió en MIeL).
    let moved: { id: number; vence: string } | undefined
    if (c.practicaId) {
      moved = db.get(`SELECT id, vence FROM recordatorios WHERE ${active} AND practica_id = ?`, [c.comisionId, c.practicaId])
    } else if (c.plazo.prorroga && c.plazo.anterior) {
      moved = db.get(`SELECT id, vence FROM recordatorios WHERE ${active} AND substr(vence, 1, 10) = ?`, [c.comisionId, c.plazo.anterior])
    } else if (c.plazo.prorroga) {
      const since = shiftDay(day, -POSTPONE_WINDOW_DAYS)
      const nearby = db.all<{ id: number; vence: string }>(
        `SELECT id, vence FROM recordatorios WHERE ${active} AND substr(vence, 1, 10) >= ? AND substr(vence, 1, 10) < ?`,
        [c.comisionId, since, day]
      )
      // Sin la fecha anterior, solo se une si no hay dudas de a cuál se refiere.
      if (nearby.length === 1) moved = nearby[0]
    }
    if (moved) {
      if (moved.vence.slice(0, 10) !== day) {
        db.run('UPDATE recordatorios SET propuesta_vence = ?, propuesta_frase = ?, cambio_el = ? WHERE id = ?', [
          c.plazo.vence,
          c.plazo.frase,
          now,
          moved.id
        ])
      }
      addSource(db, moved.id, c)
      return false
    }
    // Una prórroga de algo que no se tenía registrado solo vale si también habla de una entrega.
    if (c.plazo.prorroga && !c.plazo.plazo) return false

    // shortcut: el mismo plazo se reconoce por comisión y día; dos entregas el mismo día de la misma materia quedan juntas.
    const same = db.get<{ id: number }>(`SELECT id FROM recordatorios WHERE ${active} AND substr(vence, 1, 10) = ?`, [c.comisionId, day])
    if (same) {
      addSource(db, same.id, c)
      return false
    }

    db.run(
      `INSERT INTO recordatorios (origen, estado, titulo, vence, comision_id, practica_id, creado_el, cambio_el)
       VALUES ('miel', 'por_verificar', ?, ?, ?, ?, ?, ?)`,
      [c.titulo, c.plazo.vence, c.comisionId, c.practicaId, now, now]
    )
    addSource(db, Number(db.get<{ id: number }>('SELECT last_insert_rowid() AS id')?.id), c)
    return true
  }
}

function addSource(db: Writer, reminderId: number, c: Candidate): void {
  db.run('INSERT OR IGNORE INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace) VALUES (?, ?, ?, ?, ?)', [
    reminderId,
    c.tipo,
    c.fuenteId,
    c.plazo.frase,
    c.enlace
  ])
}

function deadline(day: string, time: string, frase: string): FoundDeadline {
  return { vence: `${day}T${time || '23:59'}`, frase, plazo: true, prorroga: false, anterior: null }
}

function shiftDay(day: string, days: number): string {
  const date = new Date(`${day}T12:00`)
  date.setDate(date.getDate() + days)
  return localStamp(date).slice(0, 10)
}
