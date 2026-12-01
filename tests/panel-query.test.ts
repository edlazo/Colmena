import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage, type Params } from '../src/core/db/database'
import { PanelQuery } from '../src/core/panel/panel-query'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

let db: AppDatabase
let query: PanelQuery
/** Miércoles 14/10/2026, 15:02 hora local. */
const NOW = new Date(2026, 9, 14, 15, 2)
const iso = (day: number, h: number, m = 0) => new Date(2026, 9, day, h, m).toISOString()

const sql = (statement: string, params: Params = []) => db.write((tx) => tx.run(statement, params))

const reminder = (id: number, titulo: string, vence: string, estado = 'confirmado', extra: { practica?: string; propuesta?: string } = {}) =>
  sql(
    `INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, propuesta_vence, propuesta_frase, creado_el, cambio_el)
     VALUES (?, 'miel', ?, ?, ?, '1001', ?, ?, ?, '2026-10-01T10:00', '2026-10-01T10:00')`,
    [id, estado, titulo, vence, extra.practica ?? null, extra.propuesta ?? null, extra.propuesta ? 'Se extiende hasta el 21/10.' : null]
  )

const message = (id: string, vistoEl: string, rol: string | null = 'Tutor/a', previo = 0) =>
  sql(
    `INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto)
     VALUES (?, '1001', '2026-10-14T09:12:00', 'Ficción, Beatriz', ?, 0, 0, 0, ?, ?, ?, NULL)`,
    [id, `Asunto ${id}`, previo, vistoEl, rol]
  )

beforeEach(async () => {
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  query = new PanelQuery(db, { now: () => NOW })
  await sql(
    `INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida)
     VALUES ('1001', 'Matemática Discreta', '3621', '01-1300', 'Alumno/a', 0, 1)`
  )
})

describe('próximas entregas', () => {
  it('las que no pasaron, de la más cercana a la más lejana, sin descartadas ni vencidas', async () => {
    await reminder(1, 'TP 3', '2026-10-24T20:00', 'por_verificar')
    await reminder(2, 'TPO N°2: Relaciones', '2026-10-14T23:30')
    await reminder(3, 'TP viejo', '2026-10-01T23:59')
    await reminder(4, 'Descartado', '2026-10-20T10:00', 'descartado')
    await reminder(5, 'Vencido', '2026-10-13T10:00', 'vencido')

    expect(query.read(null).proximas.map((p) => [p.titulo, p.estado])).toEqual([
      ['TPO N°2: Relaciones', 'confirmado'],
      ['TP 3', 'por_verificar']
    ])
  })

  it('con la práctica enlazada, muestra si ya se entregó y enlaza a la práctica', async () => {
    await sql(
      `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, previo, visto_el, cambio_el)
       VALUES ('1001', '613', 'Unidad 4: 6.13 Barreras.dat', 'Unidad 4', 'Obligatoria', NULL, '2026-10-12T18:05:00', 1, ?, ?)`,
      [iso(1, 10), iso(12, 18)]
    )
    await reminder(1, 'Unidad 4: 6.13 Barreras.dat', '2026-10-20T08:00', 'entregado', { practica: '613' })

    expect(query.read(null).proximas[0]).toMatchObject({
      estado: 'entregado',
      entregadaEl: '2026-10-12T18:05:00',
      materia: 'Matemática Discreta',
      enlace: '/portafolio/entregas/comision/1001/id/613'
    })
  })
})

describe('por verificar', () => {
  it('trae la frase original y quién la escribió', async () => {
    await message('70002', iso(14, 9, 12))
    await reminder(1, 'TP 3', '2026-10-24T20:00', 'por_verificar')
    await sql(
      `INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace)
       VALUES (1, 'mensaje', '70002', 'El TP 3 se entrega hasta el viernes 24/10 a las 20:00.', '/mensajeria/verEntrada/x')`
    )

    expect(query.read(null).porVerificar).toEqual([
      {
        id: 1,
        titulo: 'TP 3',
        materia: 'Matemática Discreta',
        vence: '2026-10-24T20:00',
        fuente: {
          tipo: 'mensaje',
          frase: 'El TP 3 se entrega hasta el viernes 24/10 a las 20:00.',
          enlace: '/mensajeria/verEntrada/x',
          autor: 'Ficción, Beatriz',
          fecha: '2026-10-14T09:12:00'
        }
      }
    ])
  })

  it('de una corrección trae quién corrigió y cuándo', async () => {
    await sql(
      `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, entrega, correccion, previo, visto_el, cambio_el)
       VALUES ('1001', '90001', 'CAJA NEGRA', '', 'Obligatoria', '2026-10-03T21:05:40', '2026-10-06T18:30:00', 0, 'x', 'x')`
    )
    await sql(
      `INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, estado, observaciones, corrector, visto_el)
       VALUES ('1001', '90001', 'correccion', '2026-10-06T18:30:00', 'A CORREGIR', 'Vuelvan a entregar antes del 24/10.', 'Ficción, Beatriz', 'x')`
    )
    await reminder(1, 'CAJA NEGRA', '2026-10-24T23:59', 'por_verificar', { practica: '90001' })
    await sql(
      `INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace)
       VALUES (1, 'correccion', '1001/90001/2026-10-06T18:30:00', 'Vuelvan a entregar antes del 24/10.', '/portafolio/entregas/comision/1001/id/90001')`
    )

    expect(query.read(null).porVerificar[0]?.fuente).toMatchObject({
      tipo: 'correccion',
      autor: 'Ficción, Beatriz',
      fecha: '2026-10-06T18:30:00'
    })
  })

  it('uno que ya pasó no se ofrece para confirmar', async () => {
    await reminder(1, 'TP viejo', '2026-10-10T20:00', 'por_verificar')

    expect(query.read(null).porVerificar).toEqual([])
  })
})

it('las prórrogas propuestas muestran la fecha de antes y la nueva', async () => {
  await reminder(1, 'CAJA BLANCA', '2026-10-16T23:59', 'confirmado', { propuesta: '2026-10-21T23:59' })

  expect(query.read(null).prorrogas).toEqual([
    {
      id: 1,
      titulo: 'CAJA BLANCA',
      materia: 'Matemática Discreta',
      vence: '2026-10-16T23:59',
      propuesta: '2026-10-21T23:59',
      frase: 'Se extiende hasta el 21/10.'
    }
  ])
})

describe('novedades de docentes', () => {
  it('mensajes de docentes y sin abrir, sin los de alumnos ni los de antes de instalar', async () => {
    await message('1', iso(14, 9), 'Tutor/a')
    await message('2', iso(14, 10), null)
    await message('3', iso(14, 11), 'Alumno/a')
    await message('4', iso(14, 12), 'Tutor/a', 1)

    expect(query.read(null).novedades.map((n) => n.key)).toEqual(['mensaje:2', 'mensaje:1'])
  })

  it('marca como nuevo lo que llegó después de cerrar la app, y deja afuera lo de hace más de una semana', async () => {
    await message('1', iso(13, 22))
    await message('2', iso(14, 9))
    await message('3', iso(5, 9))

    const novedades = query.read(iso(13, 23, 58)).novedades

    expect(novedades.map((n) => [n.key, n.nuevo])).toEqual([
      ['mensaje:2', true],
      ['mensaje:1', false]
    ])
  })

  it('incluye publicaciones del foro, correcciones y prácticas nuevas', async () => {
    await sql(
      `INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el)
       VALUES ('80001', '1001', 'Clase de consulta', '', 1, 1, 1, NULL, 0, 0, ?, ?)`,
      [iso(14, 11), iso(14, 11)]
    )
    await sql(
      `INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el)
       VALUES ('91', '80001', '91', 'Ficción, Elisa', 'Tutor/a', '2026-10-14T11:20:00', 'El jueves a las 19.', ?)`,
      [iso(14, 11, 20)]
    )
    await sql(
      `INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, correccion, estado, nota, previo, visto_el, cambio_el)
       VALUES ('1001', '50', 'CAJA NEGRA', 'U3', 'Grupal', '2026-10-13', 'VISTO', '8', 1, ?, ?),
              ('1001', '72', '7.2 Listas enlazadas', 'U5', 'Obligatoria', NULL, NULL, NULL, 0, ?, ?)`,
      [iso(1, 10), iso(13, 16, 15), iso(13, 10, 5), iso(13, 10, 5)]
    )

    expect(query.read(null).novedades.map((n) => [n.tipo, n.titulo, n.detalle])).toEqual([
      ['foro', 'Clase de consulta', 'Ficción, Elisa, Tutor/a'],
      ['correccion', 'Corrección de CAJA NEGRA', 'VISTO, nota 8'],
      ['practica', 'Práctica nueva: 7.2 Listas enlazadas', 'Matemática Discreta']
    ])
  })
})

describe('mientras la app estuvo cerrada', () => {
  it('cuenta lo que llegó después del último cierre', async () => {
    await message('1', iso(13, 20))
    await message('2', iso(14, 9))
    await message('3', iso(14, 10))

    expect(query.read(iso(13, 23, 58)).mientrasCerrada).toEqual({
      desde: iso(13, 23, 58),
      mensajes: 2,
      publicaciones: 0,
      practicas: 0,
      correcciones: 0
    })
  })

  it('no aparece la primera vez ni si no llegó nada', async () => {
    await message('1', iso(13, 20))

    expect(query.read(null).mientrasCerrada).toBeNull()
    expect(query.read(iso(13, 23, 58)).mientrasCerrada).toBeNull()
  })
})
