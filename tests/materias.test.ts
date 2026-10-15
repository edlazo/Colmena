import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'
import { MateriasService } from '../src/core/materias/materias-service'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

let db: AppDatabase
let materias: MateriasService

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))

const reminder = (titulo: string, vence: string, estado = 'confirmado', comision = '1001') =>
  sql(
    `INSERT INTO recordatorios (origen, estado, titulo, vence, comision_id, creado_el, cambio_el)
     VALUES ('miel', ?, ?, ?, ?, '2026-10-01T10:00', '2026-10-01T10:00')`,
    [estado, titulo, vence, comision]
  )

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  materias = new MateriasService(db, () => new Date(2026, 9, 14, 12, 0))
  await sql(
    `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el)
     VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1, 0, 2, '2026-10-14T10:00:00.000Z'),
            ('9001', 'Tutorías-DIIT', 'TUTO_DEP', '01', 'Alumno/a', 1, 0, NULL, NULL, NULL)`
  )
})

describe('lista de materias', () => {
  it('en el orden de MIeL, con lo pendiente y lo más próximo', async () => {
    await reminder('TP 2', '2026-10-24T23:59')
    await reminder('TP 1', '2026-10-17T23:59', 'por_verificar')
    await reminder('Ya pasó', '2026-10-10T23:59')
    await reminder('Entregado', '2026-10-20T23:59', 'entregado')

    expect(materias.list()).toEqual([
      { id: '1001', nombre: 'Álgebra', codigo: '2001', comision: '01-1300', seguida: true, pendientes: 2, proxima: { titulo: 'TP 1', vence: '2026-10-17T23:59' } },
      { id: '9001', nombre: 'Tutorías-DIIT', codigo: 'TUTO_DEP', comision: '01', seguida: false, pendientes: 0, proxima: null }
    ])
  })
})

describe('seguir una materia', () => {
  const counters = (id: string) =>
    db.get('SELECT seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el FROM comisiones WHERE id = ?', [id])

  it('dejar de seguirla conserva lo leído', async () => {
    await materias.follow('1001', false)

    expect(counters('1001')).toEqual({ seguida: 0, mensajes_sin_leer: 0, foro_sin_leer: 2, practicas_leidas_el: '2026-10-14T10:00:00.000Z' })
  })

  it('volver a seguirla empieza de cero: lo que haya cuenta como punto de partida', async () => {
    await materias.follow('1001', false)
    await materias.follow('1001', true)

    expect(counters('1001')).toEqual({ seguida: 1, mensajes_sin_leer: null, foro_sin_leer: null, practicas_leidas_el: null })
  })

  it('seguir una que ya se sigue no cambia nada, y avisa a la interfaz', async () => {
    let changes = 0
    materias.onChange(() => changes++)

    const list = await materias.follow('1001', true)

    expect(counters('1001')).toMatchObject({ mensajes_sin_leer: 0, foro_sin_leer: 2 })
    expect(list[0]?.seguida).toBe(true)
    expect(changes).toBe(1)
  })
})

describe('detalle de una materia', () => {
  beforeEach(async () => {
    await sql(
      `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, entrega, correccion, estado, nota, previo, visto_el, cambio_el)
       VALUES ('1001', '90001', 'Guía 2', 'Unidad 2', 'Obligatoria', '2026-10-03T21:05:40', '2026-10-06T18:30:00', 'A CORREGIR', '4', 0, 'x', 'x'),
              ('1001', '0', 'Otras prácticas', '', 'Opcional', NULL, NULL, NULL, NULL, 1, 'x', 'x')`
    )
    await sql(
      `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector, visto_el)
       VALUES ('1001', '90001', 'entrega', '2026-10-03T21:05:40', 1, 'tp.pdf', 'Grupo 03', NULL, NULL, NULL, NULL, NULL, 'x'),
              ('1001', '90001', 'correccion', '2026-10-06T18:30:00', NULL, NULL, NULL, NULL, 'A CORREGIR', '4', 'Falta el 3.', 'DOCENTE, ANA', 'x')`
    )
    await sql(
      `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto)
       VALUES ('70001', '1001', '2026-10-01', 'Docente, Ana', 'Bienvenida', 1, 0, 0, 1, 'x', 'Tutor/a', 'Hola'),
              ('70002', '1001', '2026-10-02', 'ALUMNO, BETO', 'Consulta', 1, 0, 0, 0, 'x', 'Alumno/a', 'Una duda'),
              ('70003', '1001', '2026-10-03', 'Docente, Ana', 'Parcial', 0, 0, 0, 0, 'x', NULL, NULL)`
    )
    await sql(
      `INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el)
       VALUES ('80001', '1001', 'Consultas', '', 1, 1, 1, NULL, 0, 0, 'x', 'x')`
    )
    await sql(
      `INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el)
       VALUES ('91', '80001', '91', 'Docente, Ana', 'Tutor/a', '2026-10-02T09:00:00', 'El parcial es el 30/10.', 'x')`
    )
    await sql(
      `INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
       VALUES ('1001', '2026-10-30', 'Álgebra', 'Primer parcial', 'Aula 12', '19:00', 1, 'x'),
              (NULL, '2026-10-12', 'Calendario personal', 'Feriado', '', '', 1, 'x')`
    )
    await reminder('TP 1', '2026-10-17T23:59')
    await reminder('Descartado', '2026-10-18T23:59', 'descartado')
  })

  it('las prácticas, con su historial de la más nueva a la más vieja', () => {
    expect(materias.get('1001')?.practicas).toEqual([
      {
        id: '90001',
        nombre: 'Guía 2',
        unidad: 'Unidad 2',
        tipo: 'Obligatoria',
        vencimiento: null,
        entrega: '2026-10-03T21:05:40',
        correccion: '2026-10-06T18:30:00',
        estado: 'A CORREGIR',
        nota: '4',
        historial: [
          { tipo: 'correccion', fecha: '2026-10-06T18:30:00', estado: 'A CORREGIR', nota: '4', observaciones: 'Falta el 3.', corrector: 'DOCENTE, ANA' },
          { tipo: 'entrega', fecha: '2026-10-03T21:05:40', numero: 1, archivo: 'tp.pdf', grupo: 'Grupo 03', mensaje: null }
        ],
        enlace: '/portafolio/entregas/comision/1001/id/90001'
      },
      expect.objectContaining({ id: '0', historial: [] })
    ])
  })

  it('los mensajes de docentes, incluso los que todavía no se abrieron; nunca los de alumnos', () => {
    expect(materias.get('1001')?.mensajes.map((m) => [m.id, m.texto])).toEqual([
      ['70003', null],
      ['70001', 'Hola']
    ])
  })

  it('las publicaciones del foro, los eventos y los recordatorios de la materia', async () => {
    await sql(`UPDATE recordatorios SET practica_id = '90001', formato = 'PDF' WHERE titulo = 'TP 1'`)
    const detalle = materias.get('1001')!

    expect(detalle.publicaciones).toEqual([
      {
        id: '91',
        tema: 'Consultas',
        autor: 'Docente, Ana',
        fecha: '2026-10-02T09:00:00',
        texto: 'El parcial es el 30/10.',
        enlace: '/forov2/mensajes/comision/1001/tema/80001'
      }
    ])
    expect(detalle.eventos).toEqual([{ fecha: '2026-10-30', nombre: 'Primer parcial', lugar: 'Aula 12', horario: '19:00' }])
    expect(detalle.recordatorios.map((r) => r.titulo)).toEqual(['TP 1'])
    expect(detalle.recordatorios[0]).toMatchObject({ practicaId: '90001', formato: 'PDF' })
  })

  it('una comisión que ya no está da null', () => {
    expect(materias.get('1234')).toBeNull()
  })
})
