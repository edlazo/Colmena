import {
  isTeacher,
  type CarpetaMaterial,
  type Comision,
  type Evento,
  type MensajeCompleto,
  type MensajeResumen,
  type PasoHistorial,
  type Practica,
  type PublicacionForo,
  type TemaForo
} from '../miel/pages'
import type { SyncStore, StoredComision } from '../sync/round'
import { localStamp } from '../local-time'
import { SettingKey, type AppDatabase, type Writer } from './database'

type ComisionRow = {
  id: string
  nombre: string
  codigo: string
  comision: string
  rol: string
  seguida: number
  mensajes_sin_leer: number | null
  foro_sin_leer: number | null
  practicas_leidas_el: string | null
  material_leido_el: string | null
}

/** Guarda en la base de datos lo que se lee de MIeL. */
export class MielStore implements SyncStore {
  private readonly db: AppDatabase
  private readonly now: () => Date

  constructor(db: AppDatabase, now: () => Date = () => new Date()) {
    this.db = db
    this.now = now
  }

  comisiones(): StoredComision[] {
    return this.db.all<ComisionRow>('SELECT * FROM comisiones ORDER BY orden').map((row) => ({
      id: row.id,
      nombre: row.nombre,
      codigo: row.codigo,
      comision: row.comision,
      rol: row.rol,
      seguida: row.seguida === 1,
      mensajesSinLeer: row.mensajes_sin_leer,
      foroSinLeer: row.foro_sin_leer,
      practicasLeidasEl: row.practicas_leidas_el,
      materialLeidoEl: row.material_leido_el
    }))
  }

  /**
   * Deja la lista de comisiones igual a la de MIeL: agrega las nuevas y borra, con todos
   * sus datos, las que ya no están. Devuelve los números de las que agregó.
   */
  saveComisiones(list: Comision[], nombre: string | null = null): Promise<string[]> {
    return this.db.write((db) => {
      if (nombre) setSetting(db, SettingKey.nombre, nombre)
      const known = new Set(db.all<{ id: string }>('SELECT id FROM comisiones').map((row) => row.id))
      const added: string[] = []

      list.forEach((c, orden) => {
        if (known.has(c.id)) {
          db.run('UPDATE comisiones SET nombre = ?, codigo = ?, comision = ?, rol = ?, orden = ? WHERE id = ?', [
            c.nombre, c.codigo, c.comision, c.rol, orden, c.id
          ])
        } else {
          db.run(
            'INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES (?, ?, ?, ?, ?, ?, ?)',
            [c.id, c.nombre, c.codigo, c.comision, c.rol, orden, isCareerSubject(c) ? 1 : 0]
          )
          added.push(c.id)
        }
        known.delete(c.id)
      })

      // Una lista vacía puede ser un problema pasajero de MIeL: no alcanza para borrar todo.
      if (list.length > 0) {
        for (const id of known) db.run('DELETE FROM comisiones WHERE id = ?', [id])
      }
      return added
    })
  }

  /** Guarda la bandeja de una comisión. Devuelve cuántos mensajes son novedad. */
  saveInbox(comisionId: string, mensajes: MensajeResumen[], sinLeer: number): Promise<number> {
    return this.db.write((db) => {
      const first = this.isFirstRead(db, comisionId, 'mensajes_sin_leer')
      let news = 0
      for (const m of mensajes) {
        if (db.get('SELECT 1 FROM mensajes WHERE id = ?', [m.id])) {
          db.run('UPDATE mensajes SET leido = ? WHERE id = ?', [flag(m.leido), m.id])
          continue
        }
        db.run(
          `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
          [m.id, comisionId, m.fecha, m.remitente, m.asunto, flag(m.leido), flag(m.adjunto), flag(m.dePractica), flag(first), this.stamp()]
        )
        if (!first) news++
      }
      db.run('UPDATE comisiones SET mensajes_sin_leer = ? WHERE id = ?', [sinLeer, comisionId])
      return news
    })
  }

  /** Guarda los temas del foro de una comisión. Devuelve cuántos son nuevos o tienen mensajes nuevos. */
  saveTopics(comisionId: string, temas: TemaForo[], sinLeer: number): Promise<number> {
    return this.db.write((db) => {
      const first = this.isFirstRead(db, comisionId, 'foro_sin_leer')
      let news = 0
      for (const t of temas) {
        const saved = db.get<{ mensajes: number; ultimo_mensaje: string | null }>(
          'SELECT mensajes, ultimo_mensaje FROM foro_temas WHERE id = ?',
          [t.id]
        )
        if (!saved) {
          db.run(
            `INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el, leido_mensajes, leido_hasta)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
            // Los temas de la primera lectura cuentan como ya leídos: no se abren.
            [t.id, comisionId, t.titulo, t.descripcion, flag(t.publico), flag(t.abierto), t.mensajes, t.ultimoMensaje, t.sinLeer, flag(first), this.stamp(), this.stamp(),
             first ? t.mensajes : null, first ? t.ultimoMensaje : null]
          )
          if (!first) news++
          continue
        }

        // Un tema ya guardado en una primera lectura es de una materia que se volvió a seguir: lo
        // que publicaron mientras no se seguía es lo previo, no se abre ni cuenta como novedad.
        const changed = !first && (saved.mensajes !== t.mensajes || saved.ultimo_mensaje !== t.ultimoMensaje)
        db.run(
          `UPDATE foro_temas SET titulo = ?, descripcion = ?, publico = ?, abierto = ?, mensajes = ?, ultimo_mensaje = ?, sin_leer = ?,
             cambio_el = CASE WHEN ? THEN ? ELSE cambio_el END,
             leido_mensajes = CASE WHEN ? THEN ? ELSE leido_mensajes END,
             leido_hasta = CASE WHEN ? THEN ? ELSE leido_hasta END
           WHERE id = ?`,
          [t.titulo, t.descripcion, flag(t.publico), flag(t.abierto), t.mensajes, t.ultimoMensaje, t.sinLeer, flag(changed), this.stamp(),
           flag(first), t.mensajes, flag(first), t.ultimoMensaje, t.id]
        )
        if (changed) news++
      }
      db.run('UPDATE comisiones SET foro_sin_leer = ? WHERE id = ?', [sinLeer, comisionId])
      return news
    })
  }

  /** Guarda las prácticas de una comisión. Devuelve cuántas son nuevas o cambiaron de fechas, estado o nota. */
  savePracticas(comisionId: string, practicas: Practica[]): Promise<number> {
    return this.db.write((db) => {
      const first = this.isFirstRead(db, comisionId, 'practicas_leidas_el')
      // Un solo momento para toda la lectura: una práctica que no cambió tiene visto_el igual a cambio_el.
      const at = this.stamp()
      let news = 0
      for (const p of practicas) {
        const saved = db.get<Record<(typeof PRACTICA_STATE)[number], string | null>>(
          `SELECT ${PRACTICA_STATE.join(', ')} FROM practicas WHERE comision_id = ? AND id = ?`,
          [comisionId, p.id]
        )
        if (!saved) {
          db.run(
            `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, correccion, estado, nota, previo, visto_el, cambio_el, detalle_de)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
            // En la primera lectura el detalle cuenta como visto, igual que lo demás.
            [comisionId, p.id, p.nombre, p.unidad, p.tipo, p.vencimiento, p.entrega, p.correccion, p.estado, p.nota, flag(first), at, at,
             first ? `${p.entrega ?? ''}|${p.correccion ?? ''}` : null]
          )
          if (!first) news++
          continue
        }

        // Igual que con los temas: después de volver a seguir la materia, lo que cambió es lo previo.
        // El detalle se abre igual (no marca nada como leído): el historial tiene que quedar al día
        // para saber si ya se volvió a entregar.
        const changed = !first && PRACTICA_STATE.some((field) => saved[field] !== p[field])
        db.run(
          `UPDATE practicas SET nombre = ?, unidad = ?, tipo = ?, vencimiento = ?, entrega = ?, correccion = ?, estado = ?, nota = ?,
             cambio_el = CASE WHEN ? THEN ? ELSE cambio_el END
           WHERE comision_id = ? AND id = ?`,
          [p.nombre, p.unidad, p.tipo, p.vencimiento, p.entrega, p.correccion, p.estado, p.nota, flag(changed), this.stamp(), comisionId, p.id]
        )
        if (changed) news++
      }
      db.run('UPDATE comisiones SET practicas_leidas_el = ? WHERE id = ?', [this.stamp(), comisionId])
      return news
    })
  }

  /**
   * Deja el material de una comisión igual al de MIeL: actualiza lo que ya estaba, agrega lo nuevo y
   * borra lo que ya no aparece. No es novedad: el aviso es "Material cargado", al terminar de bajarlo.
   */
  saveMaterial(comisionId: string, carpetas: CarpetaMaterial[]): Promise<number> {
    return this.db.write((db) => {
      const at = this.stamp()
      const kept = new Set<string>()
      let orden = 0
      for (const carpeta of carpetas) {
        for (const seccion of carpeta.secciones) {
          for (const e of seccion.elementos) {
            // Si MIeL repite un archivo en otra sección, queda en la primera.
            if (kept.has(e.id)) continue
            kept.add(e.id)
            db.run(
              `INSERT INTO material (comision_id, id, carpeta, carpeta_descripcion, seccion, seccion_descripcion, orden, tipo, nombre,
                 descripcion, lectura, subida, bytes, url, archivo, visto_el)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
               ON CONFLICT (comision_id, id) DO UPDATE SET carpeta = excluded.carpeta, carpeta_descripcion = excluded.carpeta_descripcion,
                 seccion = excluded.seccion, seccion_descripcion = excluded.seccion_descripcion, orden = excluded.orden,
                 tipo = excluded.tipo, nombre = excluded.nombre, descripcion = excluded.descripcion, lectura = excluded.lectura,
                 subida = excluded.subida, bytes = excluded.bytes, url = excluded.url, archivo = excluded.archivo`,
              [comisionId, e.id, carpeta.nombre, carpeta.descripcion, seccion.nombre, seccion.descripcion, orden++, e.tipo, e.nombre,
               e.descripcion, e.lectura, e.subida, e.bytes, e.url, e.archivo, at]
            )
          }
        }
      }
      // Igual que con las comisiones: una lista vacía puede ser un problema pasajero de MIeL.
      if (kept.size > 0) {
        const saved = db.all<{ id: string }>('SELECT id FROM material WHERE comision_id = ?', [comisionId])
        for (const { id } of saved) {
          if (!kept.has(id)) db.run('DELETE FROM material WHERE comision_id = ? AND id = ?', [comisionId, id])
        }
      }
      db.run('UPDATE comisiones SET material_leido_el = ? WHERE id = ?', [at, comisionId])
      return 0
    })
  }

  /**
   * Guarda los eventos de las comisiones seguidas y los del calendario personal, y borra los
   * que ya no aparecen: un evento que cambió de fecha o se canceló no queda repetido.
   * Devuelve cuántos son novedad.
   */
  saveEvents(eventos: Evento[]): Promise<number> {
    return this.db.write((db) => {
      const first = this.db.setting(SettingKey.calendarReadAt) === null
      const followed = new Set(
        db.all<{ id: string }>('SELECT id FROM comisiones WHERE seguida = 1').map((row) => row.id)
      )
      const kept = new Set<number>()
      let news = 0
      for (const e of eventos) {
        if (e.comisionId !== null && !followed.has(e.comisionId)) continue
        const saved = db.get<{ id: number }>('SELECT id FROM eventos WHERE fecha = ? AND curso = ? AND nombre = ?', [
          e.fecha, e.curso, e.nombre
        ])
        if (saved) {
          db.run('UPDATE eventos SET lugar = ?, horario = ? WHERE id = ?', [e.lugar, e.horario, saved.id])
          kept.add(saved.id)
          continue
        }
        db.run(
          `INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
          [e.comisionId, e.fecha, e.curso, e.nombre, e.lugar, e.horario, flag(first), this.stamp()]
        )
        kept.add(Number(db.get<{ id: number }>('SELECT last_insert_rowid() AS id')?.id))
        if (!first) news++
      }
      for (const { id } of db.all<{ id: number }>('SELECT id FROM eventos')) {
        if (!kept.has(id)) db.run('DELETE FROM eventos WHERE id = ?', [id])
      }
      setSetting(db, SettingKey.calendarReadAt, this.stamp())
      return news
    })
  }

  pendingMessages(comisionId: string, limit: number, skip: string[] = [], previo = false): string[] {
    if (limit <= 0) return []
    return this.db
      .all<{ id: string }>(
        `SELECT id FROM mensajes WHERE comision_id = ? AND previo = ${previo ? 1 : 0} AND texto IS NULL ${previo ? 'AND fecha >= ?' : ''} ${notIn(skip)}
         ORDER BY fecha DESC, id DESC LIMIT ?`,
        [comisionId, ...this.previoSince(previo), ...skip, limit]
      )
      .map((row) => row.id)
  }

  /**
   * Guarda el texto de un mensaje abierto. Abrirlo lo marcó como leído en MIeL, y `leido`
   * refleja siempre lo que dice MIeL. Si la persona ya lo vio en Colmena es otra cosa: la
   * interfaz lo deduce de `visto_el` (cuándo llegó a la app), nunca de `leido`.
   */
  saveMessage(comisionId: string, mensaje: MensajeCompleto): Promise<number> {
    return this.db.write((db) => {
      const saved = db.get<{ leido: number }>('SELECT leido FROM mensajes WHERE id = ?', [mensaje.id])
      if (!saved) return 0
      db.run('UPDATE mensajes SET rol = ?, texto = ?, leido = 1 WHERE id = ?', [mensaje.rol, mensaje.texto, mensaje.id])
      // El contador de la página principal baja en uno: se descuenta para no volver a
      // entrar a la bandeja en la próxima vuelta solo por eso.
      if (saved.leido === 0) {
        db.run('UPDATE comisiones SET mensajes_sin_leer = MAX(mensajes_sin_leer - 1, 0) WHERE id = ?', [comisionId])
      }
      return 0
    })
  }

  pendingPracticas(comisionId: string, limit: number, skip: string[] = [], previo = false): string[] {
    if (limit <= 0) return []
    // Lo previo entregado o corregido se abre una vez: su historial queda guardado.
    const which = previo
      ? 'previo = 1 AND NOT EXISTS (SELECT 1 FROM practica_historial h WHERE h.comision_id = practicas.comision_id AND h.practica_id = practicas.id)'
      : `detalle_de IS NOT ${DETAIL_KEY}`
    return this.db
      .all<{ id: string }>(
        `SELECT id FROM practicas
         WHERE comision_id = ? AND (entrega IS NOT NULL OR correccion IS NOT NULL) AND ${which}
           ${previo ? 'AND COALESCE(correccion, entrega) >= ?' : ''} ${notIn(skip)}
         ORDER BY cambio_el DESC LIMIT ?`,
        [comisionId, ...this.previoSince(previo), ...skip, limit]
      )
      .map((row) => row.id)
  }

  /** Guarda el historial de una práctica. Devuelve cuántas entregas o correcciones son nuevas. */
  savePractica(comisionId: string, practicaId: string, historial: PasoHistorial[]): Promise<number> {
    return this.db.write((db) => {
      const practica = db.get<{ previo: number; visto_el: string; cambio_el: string }>(
        'SELECT previo, visto_el, cambio_el FROM practicas WHERE comision_id = ? AND id = ?',
        [comisionId, practicaId]
      )
      if (!practica) return 0
      // Abrir por primera vez una práctica de lo previo que no cambió desde entonces: su historial tampoco es novedad.
      const firstOfPrevio =
        practica.previo === 1 &&
        practica.cambio_el === practica.visto_el &&
        !db.get('SELECT 1 FROM practica_historial WHERE comision_id = ? AND practica_id = ?', [comisionId, practicaId])
      let news = 0
      for (const p of historial) {
        const key = [comisionId, practicaId, p.tipo, p.fecha]
        if (!firstOfPrevio && !db.get('SELECT 1 FROM practica_historial WHERE comision_id = ? AND practica_id = ? AND tipo = ? AND fecha = ?', key)) news++
        const e = p.tipo === 'entrega' ? p : null
        const c = p.tipo === 'correccion' ? p : null
        db.run(
          `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector, visto_el)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
           ON CONFLICT DO UPDATE SET numero = excluded.numero, archivo = excluded.archivo, grupo = excluded.grupo, mensaje = excluded.mensaje,
             estado = excluded.estado, nota = excluded.nota, observaciones = excluded.observaciones, corrector = excluded.corrector`,
          [...key, e?.numero ?? null, e?.archivo ?? null, e?.grupo ?? null, e?.mensaje ?? null,
           c?.estado ?? null, c?.nota ?? null, c?.observaciones ?? null, c?.corrector ?? null, this.stamp()]
        )
      }
      db.run(`UPDATE practicas SET detalle_de = ${DETAIL_KEY} WHERE comision_id = ? AND id = ?`, [comisionId, practicaId])
      return news
    })
  }

  pendingTopics(comisionId: string, limit: number, skip: string[] = [], previo = false): string[] {
    if (limit <= 0) return []
    const which = previo ? 'previo = 1 AND abierto_el IS NULL' : '(leido_mensajes IS NULL OR leido_mensajes <> mensajes)'
    return this.db
      .all<{ id: string }>(
        `SELECT id FROM foro_temas
         WHERE comision_id = ? AND mensajes > 0 AND ${which} ${previo ? 'AND ultimo_mensaje >= ?' : ''} ${notIn(skip)}
         ORDER BY ultimo_mensaje DESC LIMIT ?`,
        [comisionId, ...this.previoSince(previo), ...skip, limit]
      )
      .map((row) => row.id)
  }

  /** Guarda las publicaciones de docentes de un tema abierto. Las de alumnos no se guardan. */
  saveTopicPosts(comisionId: string, temaId: string, publicaciones: PublicacionForo[]): Promise<number> {
    return this.db.write((db) => {
      const tema = db.get<{ sin_leer: number; leido_hasta: string | null; previo: number; abierto_el: string | null; leido_mensajes: number | null; mensajes: number }>(
        'SELECT sin_leer, leido_hasta, previo, abierto_el, leido_mensajes, mensajes FROM foro_temas WHERE id = ?',
        [temaId]
      )
      if (!tema) return 0
      // Un tema de lo previo que se abre por primera vez sin mensajes nuevos desde entonces: todo es lo previo.
      const allPrevio = tema.previo === 1 && tema.abierto_el === null && tema.leido_mensajes === tema.mensajes
      let news = 0
      for (const p of publicaciones) {
        if (!isTeacher(p.rol) || db.get('SELECT 1 FROM foro_publicaciones WHERE id = ?', [p.id])) continue
        // Lo que ya estaba cuando la app dio el tema por leído es lo previo: se guarda, pero no es novedad.
        const previo = allPrevio || (tema.leido_hasta !== null && p.fecha <= tema.leido_hasta)
        db.run(
          `INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el, previo)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
          [p.id, temaId, p.hiloId, p.autor, p.rol, p.fecha, p.texto, this.stamp(), flag(previo)]
        )
        if (!previo) news++
      }
      db.run('UPDATE foro_temas SET leido_mensajes = mensajes, leido_hasta = ultimo_mensaje, sin_leer = 0, abierto_el = ? WHERE id = ?', [this.stamp(), temaId])
      // Lo que tenía sin leer ese tema deja de figurar en el contador de la página principal.
      db.run('UPDATE comisiones SET foro_sin_leer = MAX(foro_sin_leer - ?, 0) WHERE id = ?', [tema.sin_leer, comisionId])
      return news
    })
  }

  lastFullCheckAt(): Date | null {
    const saved = this.db.setting(SettingKey.lastFullCheckAt)
    if (saved === null) return null
    const date = new Date(saved)
    // Una fecha ilegible equivale a no haber revisado nunca: se hace la revisión completa.
    return Number.isNaN(date.getTime()) ? null : date
  }

  async recordFullCheck(at: Date): Promise<void> {
    await this.db.write((db) => setSetting(db, SettingKey.lastFullCheckAt, at.toISOString()))
  }

  /** ¿Es la primera vez que se lee esta sección de la comisión? Lo que haya no cuenta como novedad. */
  private isFirstRead(db: Writer, comisionId: string, column: keyof ComisionRow): boolean {
    const row = db.get<ComisionRow>('SELECT * FROM comisiones WHERE id = ?', [comisionId])
    if (!row) throw new Error(`La comisión ${comisionId} no está guardada`)
    return row[column] === null
  }

  /** Para lo previo, el día desde el que se abre (`aaaa-mm-dd`); nada para lo nuevo. */
  private previoSince(previo: boolean): string[] {
    return previo ? [localStamp(new Date(this.now().getTime() - PREVIO_DAYS * DAY)).slice(0, 10)] : []
  }

  private stamp(): string {
    return this.now().toISOString()
  }
}

const PRACTICA_STATE = ['vencimiento', 'entrega', 'correccion', 'estado', 'nota'] as const

/** Entrega y corrección que muestra la lista de prácticas: si no coinciden con `detalle_de`, hay que abrir el detalle. */
/**
 * De lo previo se abre solo lo de la última semana: lo más viejo rara vez trae un plazo que no
 * haya pasado, y así lo previo termina en las primeras vueltas. Un plazo anunciado antes se carga a mano.
 */
const PREVIO_DAYS = 7
const DAY = 24 * 60 * 60_000

const DETAIL_KEY = "COALESCE(entrega, '') || '|' || COALESCE(correccion, '')"

/**
 * Las materias de la carrera tienen un código numérico. Las que no, como Tutorías,
 * quedan sin seguir hasta que el usuario las active.
 */
function isCareerSubject(comision: Comision): boolean {
  return /^\d+$/.test(comision.codigo)
}

/** `AND id NOT IN (?, ?…)` para los ids de `skip`; vacío si no hay ninguno. */
function notIn(skip: string[]): string {
  return skip.length === 0 ? '' : `AND id NOT IN (${skip.map(() => '?').join(', ')})`
}

function setSetting(db: Writer, key: string, value: string): void {
  db.run('INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)', [key, value])
}

function flag(value: boolean): number {
  return value ? 1 : 0
}
