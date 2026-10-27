import { randomBytes } from 'node:crypto'
import { beforeEach, describe, expect, it } from 'vitest'
import { KEY_BYTES } from '../src/core/db/cipher'
import { AppDatabase, type BlobStorage } from '../src/core/db/database'
import { BrakeError } from '../src/core/brake/brake'
import { DatabaseAccountData } from '../src/core/db/account-data'
import { MielStore } from '../src/core/db/miel-store'
import { MateriasService } from '../src/core/materias/materias-service'
import { NotificationPlanner } from '../src/core/notifications/planner'
import {
  NotLoggedInError,
  UnexpectedPageError,
  type BandejaDeEntrada,
  type CarpetaMaterial,
  type Comision,
  type ElementoMaterial,
  type Evento,
  type MensajeCompleto,
  type MensajeResumen,
  type PaginaPrincipal,
  type PasoHistorial,
  type Practica,
  type PublicacionForo,
  type TemaForo
} from '../src/core/miel/pages'
import { IncompleteRoundError, MAX_OPEN_ATTEMPTS, MAX_OPENS_PER_ROUND, MAX_PREVIO_PER_ROUND, SyncRound, type MielPages } from '../src/core/sync/round'

class MemoryStorage implements BlobStorage {
  data: Uint8Array | null = null
  read = async (): Promise<Uint8Array | null> => this.data
  write = async (data: Uint8Array): Promise<void> => void (this.data = data)
}

const comision = (id: string, codigo: string, mensajes = 0, foro = 0): Comision => ({
  id,
  nombre: `Materia ${id}`,
  codigo,
  comision: '01-1300',
  rol: 'Alumno/a',
  sinLeer: { mensajes, foro }
})

const mensaje = (id: string, asunto = 'Aviso'): MensajeResumen => ({
  id,
  fecha: '2026-10-10',
  remitente: 'Docente, Ana',
  asunto,
  leido: false,
  adjunto: false,
  dePractica: false
})

const tema = (id: string, mensajes = 3, ultimoMensaje = '2026-10-10T10:00:00'): TemaForo => ({
  id,
  titulo: `Tema ${id}`,
  descripcion: 'Consultas',
  publico: true,
  abierto: true,
  mensajes,
  ultimoMensaje,
  sinLeer: 0
})

const practica = (id: string, estado: string | null = null): Practica => ({
  id,
  nombre: `TP ${id}`,
  unidad: 'Unidad 1',
  tipo: 'Obligatoria',
  vencimiento: null,
  entrega: null,
  correccion: null,
  estado,
  nota: null
})

const evento = (nombre: string, comisionId: string | null): Evento => ({
  fecha: '2026-10-30',
  comisionId,
  curso: comisionId ? `Materia ${comisionId}` : 'Calendario personal',
  nombre,
  lugar: '',
  horario: ''
})

const elemento = (id: string, cambios: Partial<ElementoMaterial> = {}): ElementoMaterial => ({
  id,
  tipo: 'archivo',
  nombre: `Archivo ${id}`,
  descripcion: null,
  lectura: 'Obligatoria',
  subida: '2026-08-10',
  bytes: 1024,
  url: `/contenido/event/descargarElemento/comision/1001/a/a${id}.pdf/id/${id}`,
  archivo: `a${id}.pdf`,
  ...cambios
})

/** Una carpeta con sus secciones: `[nombre de la sección, elementos]`. */
const carpeta = (nombre: string, secciones: [string, ElementoMaterial[]][]): CarpetaMaterial => ({
  nombre,
  descripcion: null,
  secciones: secciones.map(([seccion, elementos]) => ({ nombre: seccion, descripcion: null, elementos }))
})

/** MIeL de mentira: devuelve lo que se le cargue y anota qué páginas se pidieron. */
class FakePages implements MielPages {
  opened: string[] = []
  comisiones: Comision[] = [comision('1001', '2001'), comision('1002', '2002'), comision('9001', 'TUTO_DEP', 1)]
  inboxes: Record<string, MensajeResumen[]> = { '1001': [mensaje('70001')], '1002': [] }
  topics: Record<string, TemaForo[]> = { '1001': [tema('80001')], '1002': [] }
  practicasOf: Record<string, Practica[]> = { '1001': [practica('90001')], '1002': [practica('0')] }
  eventos: Evento[] = [evento('Primer parcial', '1001')]
  /** Errores que lanza la página principal, de a uno por pedido. */
  mainPageErrors: Error[] = []
  failing: string | null = null
  /** Página en la que salta el freno de emergencia. */
  braking: string | null = null

  nombre: string | null = 'PRUEBA, ALUMNO'

  async mainPage(): Promise<PaginaPrincipal> {
    this.opened.push('principal')
    const error = this.mainPageErrors.shift()
    if (error) throw error
    return { comisiones: this.comisiones, nombre: this.nombre }
  }

  async inbox(id: string): Promise<BandejaDeEntrada> {
    this.open(`mensajes ${id}`)
    return { mensajes: this.inboxes[id] ?? [], paginas: 1 }
  }

  async forumTopics(id: string): Promise<TemaForo[]> {
    this.open(`foro ${id}`)
    return this.topics[id] ?? []
  }

  async practicas(id: string): Promise<Practica[]> {
    this.open(`practicas ${id}`)
    return this.practicasOf[id] ?? []
  }

  /** Historial de cada práctica, por `<comisión>/<práctica>`. */
  historiales: Record<string, PasoHistorial[]> = {}

  async practica(comisionId: string, id: string): Promise<PasoHistorial[]> {
    this.open(`practica ${comisionId}/${id}`)
    return this.historiales[`${comisionId}/${id}`] ?? []
  }

  async calendar(): Promise<Evento[]> {
    this.open('calendario')
    return this.eventos
  }

  materialOf: Record<string, CarpetaMaterial[]> = { '1001': [carpeta('Unidad 1', [['Clase 1', [elemento('60001')]]])] }

  async material(id: string): Promise<CarpetaMaterial[]> {
    this.open(`material ${id}`)
    return this.materialOf[id] ?? []
  }

  /** Texto de cada mensaje abierto; si no se cargó, uno genérico de una docente. */
  messages: Record<string, Partial<MensajeCompleto>> = {}
  /** Publicaciones de cada tema abierto. */
  posts: Record<string, PublicacionForo[]> = {}

  async message(_comisionId: string, id: string): Promise<MensajeCompleto> {
    this.open(`mensaje ${id}`)
    return {
      id,
      asunto: 'Aviso',
      remitente: 'Docente, Ana',
      rol: 'Tutor/a',
      fecha: '2026-10-01T10:00:00',
      texto: 'Texto del mensaje',
      ...this.messages[id]
    }
  }

  async topic(_comisionId: string, id: string): Promise<PublicacionForo[]> {
    this.open(`tema ${id}`)
    return this.posts[id] ?? []
  }

  private open(page: string): void {
    this.opened.push(page)
    if (this.failing === page) throw new UnexpectedPageError('la página cambió')
    if (this.braking === page) throw new BrakeError('Freno de emergencia activado: MIeL respondió 503 (servicio no disponible).')
  }
}

const HOUR = 60 * 60_000

let db: AppDatabase
let pages: FakePages
let now: Date
let waits: number[]
let sessionRecoveries: number
let sessionRecovers: boolean
let random: () => number
/** Comisiones con entregas sin confirmar. */
let practicasDue: string[]

const count = (table: string, where = '1 = 1') =>
  Number(db.get<{ n: number }>(`SELECT COUNT(*) AS n FROM ${table} WHERE ${where}`)?.n)

let instance: SyncRound | null = null

/** Una vuelta. Todas las del test usan el mismo `SyncRound`, como en la app. */
function round(signal: AbortSignal = new AbortController().signal) {
  instance ??= new SyncRound({
    pages,
    store: new MielStore(db, () => now),
    ensureSession: async () => {
      sessionRecoveries++
      return sessionRecovers
    },
    wait: async (ms) => void waits.push(ms),
    random: () => random(),
    now: () => now,
    practicasDue: () => practicasDue
  })
  return instance.run(signal)
}

/** Corre la primera vuelta, que deja todo como punto de partida, y limpia las anotaciones. */
async function afterFirstRound() {
  await round()
  pages.opened = []
  waits = []
  now = new Date(now.getTime() + 20 * 60_000)
}

beforeEach(async () => {
  instance = null
  db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
  pages = new FakePages()
  now = new Date('2026-10-14T13:00:00.000Z')
  waits = []
  sessionRecoveries = 0
  sessionRecovers = true
  random = () => 0.5
  practicasDue = []
})

describe('primera vuelta', () => {
  it('guarda el nombre de la persona que muestra la página principal', async () => {
    await round()

    expect(db.setting('nombre')).toBe('PRUEBA, ALUMNO')
  })

  it('lee todas las secciones de las materias de la carrera y el calendario, y abre lo previo para buscar plazos', async () => {
    const summary = await round()

    expect([...pages.opened].sort()).toEqual([
      'calendario',
      'foro 1001',
      'foro 1002',
      'material 1001',
      'material 1002',
      'mensaje 70001',
      'mensajes 1001',
      'mensajes 1002',
      'practicas 1001',
      'practicas 1002',
      'principal',
      'tema 80001'
    ])
    expect(pages.opened[0]).toBe('principal')
    expect(summary).toEqual({ paginas: 12, novedades: 0, completa: true })
  })

  it('no sigue las comisiones que no son de la carrera', async () => {
    await round()

    expect(db.get('SELECT seguida FROM comisiones WHERE id = ?', ['9001'])).toEqual({ seguida: 0 })
    expect(pages.opened.filter((p) => p.endsWith('9001'))).toEqual([])
  })

  it('lo que ya estaba queda guardado como punto de partida, no como novedad', async () => {
    await round()

    expect(count('mensajes', 'previo = 1')).toBe(1)
    expect(count('foro_temas', 'previo = 1')).toBe(1)
    expect(count('practicas', 'previo = 1')).toBe(2)
    expect(count('eventos', 'previo = 1')).toBe(1)
  })

  it('espera entre 3 y 15 segundos antes de cada página, menos la principal', async () => {
    await round()

    expect(waits).toEqual(Array(11).fill(9000))
  })
})

describe('vueltas siguientes', () => {
  it('si no cambió ningún contador, termina con una sola petición', async () => {
    await afterFirstRound()

    expect(await round()).toEqual({ paginas: 1, novedades: 0, completa: false })
    expect(pages.opened).toEqual(['principal'])
    expect(waits).toEqual([])
  })

  it('si sube el contador de mensajes de una materia, entra solo a esa bandeja y abre el mensaje nuevo', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 1)
    pages.inboxes['1001'] = [mensaje('70002', 'Cambio de aula'), mensaje('70001')]

    const summary = await round()

    expect(pages.opened).toEqual(['principal', 'mensajes 1001', 'mensaje 70002'])
    expect(summary).toEqual({ paginas: 3, novedades: 1, completa: false })
    expect(db.get('SELECT asunto, previo, leido FROM mensajes WHERE id = ?', ['70002'])).toEqual({
      asunto: 'Cambio de aula',
      previo: 0,
      leido: 1
    })
  })

  it('después de abrir la novedad no vuelve a entrar: MIeL ya la cuenta como leída', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 1)
    pages.inboxes['1001'] = [mensaje('70002'), mensaje('70001')]
    await round()
    pages.opened = []
    // Abrirlo lo marcó como leído en MIeL: el contador vuelve a cero.
    pages.comisiones[0] = comision('1001', '2001', 0)

    await round()

    expect(pages.opened).toEqual(['principal'])
  })

  it('si el contador baja porque el usuario leyó en MIeL, entra y actualiza sin novedades', async () => {
    // Más no leídos de lo que se abre de lo previo en una vuelta: dos quedan sin abrir.
    const viejos = Array.from({ length: MAX_PREVIO_PER_ROUND + 2 }, (_, i) => mensaje(String(70100 + i)))
    pages.comisiones[0] = comision('1001', '2001', viejos.length)
    pages.inboxes['1001'] = viejos
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 0)
    pages.inboxes['1001'] = viejos.map((m) => ({ ...m, leido: true }))

    const summary = await round()

    expect(pages.opened.slice(0, 2)).toEqual(['principal', 'mensajes 1001'])
    expect(summary.novedades).toBe(0)
    expect(count('mensajes', 'leido = 0')).toBe(0)
  })

  it('un tema del foro con mensajes nuevos cuenta como novedad', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 0, 2)
    pages.topics['1001'] = [tema('80001', 5, '2026-10-14T09:30:00'), tema('80002')]

    const summary = await round()

    expect(pages.opened).toEqual(['principal', 'foro 1001', 'tema 80001', 'tema 80002'])
    expect(summary.novedades).toBe(2)
    expect(db.get('SELECT mensajes, cambio_el FROM foro_temas WHERE id = ?', ['80001'])).toEqual({
      mensajes: 5,
      cambio_el: now.toISOString()
    })
  })

  it('recorre las materias en un orden distinto según el azar', async () => {
    const orders = new Set<string>()
    for (const value of [0, 0.99]) {
      db = await AppDatabase.open({ storage: new MemoryStorage(), key: randomBytes(KEY_BYTES) })
      pages = new FakePages()
      random = () => value
      await round()
      orders.add(pages.opened.filter((p) => p.startsWith('mensajes')).join(','))
    }

    expect(orders.size).toBe(2)
  })
})

describe('prácticas y calendario', () => {
  it('se revisan cada cuatro horas, no en cada vuelta', async () => {
    await afterFirstRound()
    now = new Date(now.getTime() + 3 * HOUR)
    expect((await round()).completa).toBe(false)
    pages.opened = []

    now = new Date(now.getTime() + HOUR)
    const summary = await round()

    expect(pages.opened).toEqual(['principal', 'practicas 1001', 'practicas 1002', 'calendario'])
    expect(summary).toEqual({ paginas: 4, novedades: 0, completa: true })
  })

  it('la de una comisión con una entrega sin confirmar se lee en la vuelta siguiente, sin esperar la revisión completa', async () => {
    await afterFirstRound()
    practicasDue = ['1002']

    expect((await round()).completa).toBe(false)
    expect(pages.opened).toEqual(['principal', 'practicas 1002'])
  })

  it('una práctica nueva, una corrección y un evento nuevo cuentan como novedad', async () => {
    await afterFirstRound()
    now = new Date(now.getTime() + 4 * HOUR)
    pages.practicasOf['1001'] = [practica('90001', 'Aprobado'), practica('90002')]
    pages.eventos = [evento('Primer parcial', '1001'), evento('Recuperatorio', '1002')]

    const summary = await round()

    expect(summary.novedades).toBe(3)
    expect(db.get('SELECT estado, previo, cambio_el FROM practicas WHERE id = ?', ['90001'])).toEqual({
      estado: 'Aprobado',
      previo: 1,
      cambio_el: now.toISOString()
    })
    expect(db.get('SELECT previo FROM eventos WHERE nombre = ?', ['Recuperatorio'])).toEqual({ previo: 0 })
  })

  it('un evento que cambia de fecha no queda repetido y uno cancelado desaparece', async () => {
    pages.eventos = [evento('Primer parcial', '1001'), evento('Estudiar', null)]
    await afterFirstRound()
    now = new Date(now.getTime() + 4 * HOUR)
    pages.eventos = [{ ...evento('Primer parcial', '1001'), fecha: '2026-11-06' }]

    const summary = await round()

    expect(db.all('SELECT nombre, fecha, previo FROM eventos')).toEqual([
      { nombre: 'Primer parcial', fecha: '2026-11-06', previo: 0 }
    ])
    expect(summary.novedades).toBe(1)
  })

  it('si la fecha de la última revisión completa es ilegible, la hace de nuevo', async () => {
    await afterFirstRound()
    await db.write((tx) => tx.run(`UPDATE ajustes SET valor = 'cualquier cosa' WHERE clave = 'ultima_revision_completa'`))

    expect((await round()).completa).toBe(true)
  })

  it('guarda los eventos personales y descarta los de comisiones que no se siguen', async () => {
    pages.eventos = [evento('Tutoría grupal', '9001'), evento('Estudiar', null), evento('Primer parcial', '1001')]

    await round()

    expect(db.all('SELECT nombre FROM eventos ORDER BY nombre')).toEqual([
      { nombre: 'Estudiar' },
      { nombre: 'Primer parcial' }
    ])
  })
})

describe('cambios de comisiones', () => {
  it('una comisión nueva se agrega y su contenido queda como punto de partida', async () => {
    await afterFirstRound()
    pages.comisiones.push(comision('1003', '2003', 2))
    pages.inboxes['1003'] = [mensaje('70010'), mensaje('70011')]

    const summary = await round()

    expect(pages.opened).toEqual(['principal', 'mensajes 1003', 'mensaje 70011', 'mensaje 70010', 'foro 1003', 'practicas 1003', 'material 1003'])
    expect(summary.novedades).toBe(0)
    expect(count('mensajes', `comision_id = '1003' AND previo = 1`)).toBe(2)
  })

  it('una comisión que ya no está en MIeL se borra con todos sus datos', async () => {
    await afterFirstRound()
    pages.comisiones = pages.comisiones.filter((c) => c.id !== '1001')

    await round()

    expect(db.all('SELECT id FROM comisiones ORDER BY id')).toEqual([{ id: '1002' }, { id: '9001' }])
    expect(count('mensajes')).toBe(0)
    expect(count('foro_temas')).toBe(0)
    expect(count('practicas', `comision_id = '1001'`)).toBe(0)
    expect(count('material')).toBe(0)
    expect(count('eventos')).toBe(0)
  })

  it('si MIeL no muestra ninguna materia, no borra nada', async () => {
    await afterFirstRound()
    pages.comisiones = []

    await round()

    expect(count('comisiones')).toBe(3)
    expect(count('mensajes')).toBe(1)
  })
})

describe('material', () => {
  const DAY = 24 * HOUR
  const guardado = () => db.all('SELECT id, carpeta, seccion, orden, tipo, nombre, subida FROM material WHERE comision_id = ? ORDER BY orden', ['1001'])

  it('lee la lista de cada materia seguida la primera vez y después una vez por día', async () => {
    await afterFirstRound()
    await round()
    expect(pages.opened.filter((p) => p.startsWith('material'))).toEqual([])

    now = new Date(now.getTime() + DAY)
    await round()
    expect(pages.opened.filter((p) => p.startsWith('material')).sort()).toEqual(['material 1001', 'material 1002'])
  })

  it('guarda cada elemento con su carpeta y su sección, en el orden de MIeL, y no lo cuenta como novedad', async () => {
    pages.materialOf['1001'] = [
      carpeta('Unidad 1', [['Clase 1', [elemento('1'), elemento('2', { tipo: 'link', url: 'https://example.com/a', bytes: null, archivo: null })]]]),
      carpeta('Unidad 2', [['Guías', [elemento('3')]]])
    ]

    expect((await round()).novedades).toBe(0)
    expect(guardado()).toEqual([
      { id: '1', carpeta: 'Unidad 1', seccion: 'Clase 1', orden: 0, tipo: 'archivo', nombre: 'Archivo 1', subida: '2026-08-10' },
      { id: '2', carpeta: 'Unidad 1', seccion: 'Clase 1', orden: 1, tipo: 'link', nombre: 'Archivo 2', subida: '2026-08-10' },
      { id: '3', carpeta: 'Unidad 2', seccion: 'Guías', orden: 2, tipo: 'archivo', nombre: 'Archivo 3', subida: '2026-08-10' }
    ])
  })

  it('al leerla de nuevo actualiza lo que cambió y borra lo que ya no está en MIeL', async () => {
    pages.materialOf['1001'] = [carpeta('Unidad 1', [['Clase 1', [elemento('1'), elemento('2')]]])]
    await afterFirstRound()
    const visto = db.get('SELECT visto_el FROM material WHERE id = ?', ['1'])

    pages.materialOf['1001'] = [carpeta('Unidad 2', [['Clase 4', [elemento('1', { nombre: 'Clase 1 corregida', subida: '2026-09-01' })]]])]
    now = new Date(now.getTime() + DAY)
    await round()

    expect(guardado()).toEqual([
      { id: '1', carpeta: 'Unidad 2', seccion: 'Clase 4', orden: 0, tipo: 'archivo', nombre: 'Clase 1 corregida', subida: '2026-09-01' }
    ])
    expect(db.get('SELECT visto_el FROM material WHERE id = ?', ['1'])).toEqual(visto)
  })

  it('un elemento repetido queda en su primera sección, y una lista vacía no borra nada', async () => {
    pages.materialOf['1001'] = [carpeta('Unidad 1', [['Clase 1', [elemento('1')]], ['Repaso', [elemento('1'), elemento('2')]]])]
    await afterFirstRound()
    expect(guardado()).toEqual([
      { id: '1', carpeta: 'Unidad 1', seccion: 'Clase 1', orden: 0, tipo: 'archivo', nombre: 'Archivo 1', subida: '2026-08-10' },
      { id: '2', carpeta: 'Unidad 1', seccion: 'Repaso', orden: 1, tipo: 'archivo', nombre: 'Archivo 2', subida: '2026-08-10' }
    ])

    pages.materialOf['1001'] = []
    now = new Date(now.getTime() + DAY)
    await round()

    expect(count('material', `comision_id = '1001'`)).toBe(2)
  })
})

describe('sesión vencida', () => {
  it('recupera la sesión una vez y vuelve a pedir la página principal', async () => {
    pages.mainPageErrors = [new NotLoggedInError()]

    const summary = await round()

    expect(sessionRecoveries).toBe(1)
    expect(pages.opened.slice(0, 2)).toEqual(['principal', 'principal'])
    expect(summary.completa).toBe(true)
  })

  it('si no puede recuperarla, la vuelta falla sin pedir nada más', async () => {
    pages.mainPageErrors = [new NotLoggedInError()]
    sessionRecovers = false

    await expect(round()).rejects.toBeInstanceOf(NotLoggedInError)
    expect(pages.opened).toEqual(['principal'])
  })

  it('si la página sigue sin poder leerse después de recuperar la sesión, avisa', async () => {
    pages.mainPageErrors = [new UnexpectedPageError('cambió'), new UnexpectedPageError('cambió')]

    await expect(round()).rejects.toBeInstanceOf(UnexpectedPageError)
    expect(sessionRecoveries).toBe(1)
  })
})

describe('fallos y cortes', () => {
  it('si una sección no se puede leer, sigue con las demás y al final avisa cuáles fallaron', async () => {
    pages.failing = 'foro 1001'

    const error = await round().catch((err: unknown) => err)

    expect(error).toBeInstanceOf(IncompleteRoundError)
    expect((error as IncompleteRoundError).fallidas).toEqual([
      'foro de Materia 1001 (No se pudo leer la página de MIeL: la página cambió)'
    ])
    expect((error as IncompleteRoundError).summary).toEqual({ paginas: 11, novedades: 0, completa: true })
    expect(pages.opened).toContain('calendario')
    expect(count('mensajes')).toBe(1)
    expect(count('eventos')).toBe(1)
  })

  it('una sección que falla se reintenta en la vuelta siguiente, sin repetir la revisión completa', async () => {
    pages.failing = 'foro 1001'
    await round().catch(() => undefined)
    pages.opened = []
    pages.failing = null
    now = new Date(now.getTime() + 20 * 60_000)

    expect(await round()).toEqual({ paginas: 3, novedades: 0, completa: false })
    expect(pages.opened).toEqual(['principal', 'foro 1001', 'tema 80001'])
  })

  it('si salta el freno de emergencia, la vuelta termina ahí sin pedir las demás secciones', async () => {
    random = () => 0.99
    pages.braking = 'mensajes 1001'

    await expect(round()).rejects.toBeInstanceOf(BrakeError)
    expect(pages.opened.at(-1)).toBe('mensajes 1001')
    expect(pages.opened).not.toContain('calendario')
  })

  it('al cortarse no pide más páginas', async () => {
    const abort = new AbortController()
    abort.abort()

    await expect(round(abort.signal)).rejects.toThrow()
    expect(pages.opened).toEqual(['principal'])
  })
})

describe('cerrar sesión durante una vuelta', () => {
  /** Página que queda "en camino" hasta que el test la entrega. */
  function delayed<T>(value: () => T) {
    let deliver = () => {}
    let requested = () => {}
    const asked = new Promise<void>((resolve) => (requested = resolve))
    const page = async (): Promise<T> => {
      requested()
      await new Promise<void>((resolve) => (deliver = resolve))
      return value()
    }
    return { page, asked, deliver: () => deliver() }
  }

  /** Lo que hace cerrar sesión: corta la vuelta y borra los datos de la cuenta. */
  async function signOut(abort: AbortController, data: DatabaseAccountData) {
    abort.abort()
    await data.wipe()
  }

  it('si la página principal llega después de cerrar sesión, la otra cuenta no hereda sus materias', async () => {
    const data = new DatabaseAccountData(db)
    await data.claim('alumno')
    const main = delayed(() => ({ comisiones: pages.comisiones, nombre: pages.nombre }))
    pages.mainPage = main.page
    const abort = new AbortController()
    const running = round(abort.signal)
    await main.asked

    await signOut(abort, data)
    main.deliver()
    await expect(running).rejects.toThrow()
    await data.claim('otra')

    expect(count('comisiones')).toBe(0)
  })

  it('si el calendario llega después de cerrar sesión, la otra cuenta no hereda los eventos', async () => {
    const data = new DatabaseAccountData(db)
    await data.claim('alumno')
    pages.eventos = [evento('Estudiar para el parcial', null)]
    const calendar = delayed(() => pages.eventos)
    pages.calendar = calendar.page
    const abort = new AbortController()
    const running = round(abort.signal)
    await calendar.asked

    await signOut(abort, data)
    calendar.deliver()
    await expect(running).rejects.toThrow()
    await data.claim('otra')

    expect(count('eventos')).toBe(0)
    expect(count('comisiones')).toBe(0)
  })

  it('la cuenta que entra no hereda datos que quedaron sin dueño', async () => {
    await round()
    expect(count('comisiones')).toBe(3)

    await new DatabaseAccountData(db).claim('otra')

    expect(count('comisiones')).toBe(0)
    expect(count('mensajes')).toBe(0)
  })
})

describe('detalle de las prácticas', () => {
  const corregida = (id: string, correccion: string): Practica => ({ ...practica(id), entrega: '2026-10-03T21:05:40', correccion })
  const historial: PasoHistorial[] = [
    { tipo: 'correccion', fecha: '2026-10-06T18:30:00', estado: 'A CORREGIR', nota: '4', observaciones: 'Entregar antes del 24/10.', corrector: 'DOCENTE, ANA' },
    { tipo: 'entrega', numero: 1, fecha: '2026-10-03T21:05:40', archivo: 'tp.pdf', grupo: null, mensaje: null }
  ]
  const fullRound = () => {
    now = new Date(now.getTime() + 4 * HOUR)
    pages.opened = []
    return round()
  }

  it('lo que ya estaba entregado o corregido se abre una vez, para buscar plazos, sin contar como novedad', async () => {
    pages.practicasOf['1001'] = [corregida('90001', '2026-10-12T18:30:00')]
    pages.historiales['1001/90001'] = historial

    const summary = await round()

    expect(pages.opened.filter((p) => p.startsWith('practica '))).toEqual(['practica 1001/90001'])
    expect(count('practica_historial')).toBe(2)
    expect(summary.novedades).toBe(0)

    await fullRound()
    expect(pages.opened.filter((p) => p.startsWith('practica '))).toEqual([])
  })

  it('cuando cambia la corrección, abre el detalle enseguida y guarda el historial', async () => {
    await afterFirstRound()
    pages.practicasOf['1001'] = [corregida('90001', '2026-10-06T18:30:00')]
    pages.historiales['1001/90001'] = historial

    const summary = await fullRound()

    expect(pages.opened.indexOf('practica 1001/90001')).toBe(pages.opened.indexOf('practicas 1001') + 1)
    expect(db.all('SELECT tipo, fecha, nota, observaciones, archivo FROM practica_historial ORDER BY fecha DESC')).toEqual([
      { tipo: 'correccion', fecha: '2026-10-06T18:30:00', nota: '4', observaciones: 'Entregar antes del 24/10.', archivo: null },
      { tipo: 'entrega', fecha: '2026-10-03T21:05:40', nota: null, observaciones: null, archivo: 'tp.pdf' }
    ])
    // La corrección en la lista y las dos del historial.
    expect(summary.novedades).toBe(3)

    await fullRound()
    expect(pages.opened).not.toContain('practica 1001/90001')
  })

  it('una práctica sin entregas ni correcciones no se abre', async () => {
    await afterFirstRound()
    pages.practicasOf['1001'] = [practica('90001'), practica('90002')]

    await fullRound()

    expect(pages.opened.filter((p) => p.startsWith('practica '))).toEqual([])
  })

  it('si el detalle no se puede leer, lo reintenta en la vuelta siguiente sin releer la lista', async () => {
    await afterFirstRound()
    pages.practicasOf['1001'] = [corregida('90001', '2026-10-06T18:30:00')]
    pages.failing = 'practica 1001/90001'
    await fullRound().catch(() => undefined)

    pages.failing = null
    pages.opened = []
    now = new Date(now.getTime() + 20 * 60_000)
    await round()

    expect(pages.opened).toEqual(['principal', 'practica 1001/90001'])
  })
})

describe('volver a seguir una materia', () => {
  const docente = (id: string, fecha: string): PublicacionForo => ({
    id,
    hiloId: id,
    autor: 'Docente, Ana',
    rol: 'Tutor/a',
    fecha,
    texto: `Publicación ${id}`
  })
  /** Lo que el Notifier avisaría desde `since`: lo que de verdad le llega a la persona. */
  const avisos = (since: Date) => new NotificationPlanner(db, () => now).news(since.toISOString()).map((n) => n.clave)

  it('las publicaciones de mientras no se seguía no se avisan, ni cuando llega una nueva al mismo tema', async () => {
    const materias = new MateriasService(db, () => now)
    await afterFirstRound()
    await materias.follow('1001', false)

    // Mientras no se sigue, el tema suma dos publicaciones.
    pages.comisiones[0] = comision('1001', '2001', 0, 2)
    pages.topics['1001'] = [{ ...tema('80001', 5, '2026-10-12T09:30:00'), sinLeer: 2 }]
    await materias.follow('1001', true)
    const since = now
    now = new Date(now.getTime() + 20 * 60_000)
    await round()

    // Llega una publicación nueva: se abre el tema y MIeL muestra las tres.
    pages.comisiones[0] = comision('1001', '2001', 0, 3)
    pages.topics['1001'] = [{ ...tema('80001', 6, '2026-10-14T18:00:00'), sinLeer: 1 }]
    pages.posts['80001'] = [docente('81', '2026-10-11T10:00:00'), docente('82', '2026-10-12T09:30:00'), docente('83', '2026-10-14T18:00:00')]
    now = new Date(now.getTime() + 20 * 60_000)
    await round()

    expect(avisos(since)).toEqual(['foro:83'])
    // Las viejas igual quedan guardadas, para verlas en la materia.
    expect(db.all('SELECT id FROM foro_publicaciones ORDER BY id')).toEqual([{ id: '81' }, { id: '82' }, { id: '83' }])
  })

  it('un tema de la primera lectura tampoco avisa sus publicaciones viejas cuando llega una nueva', async () => {
    await afterFirstRound()
    const since = now
    pages.comisiones[0] = comision('1001', '2001', 0, 1)
    pages.topics['1001'] = [{ ...tema('80001', 4, '2026-10-14T18:00:00'), sinLeer: 1 }]
    pages.posts['80001'] = [docente('81', '2026-10-01T10:00:00'), docente('83', '2026-10-14T18:00:00')]

    await round()

    expect(avisos(since)).toEqual(['foro:83'])
  })

  it('una corrección de mientras no se seguía no se avisa, pero el detalle se abre para tener el historial al día', async () => {
    const materias = new MateriasService(db, () => now)
    await afterFirstRound()
    await materias.follow('1001', false)

    pages.practicasOf['1001'] = [{ ...practica('90001', 'A CORREGIR'), entrega: '2026-10-03T21:05:40', correccion: '2026-10-06T18:30:00' }]
    pages.historiales['1001/90001'] = [
      { tipo: 'correccion', fecha: '2026-10-06T18:30:00', estado: 'A CORREGIR', nota: null, observaciones: 'Falta el ejercicio 3.', corrector: 'Docente, Ana' },
      { tipo: 'entrega', fecha: '2026-10-03T21:05:40', numero: 1, archivo: 'tp.pdf', grupo: null, mensaje: null }
    ]
    await materias.follow('1001', true)
    const since = now
    now = new Date(now.getTime() + 4 * HOUR)
    pages.opened = []
    await round()

    expect(pages.opened).toContain('practica 1001/90001')
    expect(db.all('SELECT tipo FROM practica_historial ORDER BY fecha')).toEqual([{ tipo: 'entrega' }, { tipo: 'correccion' }])
    expect(avisos(since)).toEqual([])
  })
})

describe('abrir mensajes y temas', () => {
  const post = (id: string, rol: string, texto: string): PublicacionForo => ({
    id,
    hiloId: '90',
    autor: rol === 'Tutor/a' ? 'Docente, Ana' : 'ALUMNO, BRUNO',
    rol,
    fecha: '2026-10-14T09:00:00',
    texto
  })

  it('guarda el texto y el rol de cada mensaje nuevo', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 1)
    pages.inboxes['1001'] = [mensaje('70002'), mensaje('70001')]
    pages.messages['70002'] = { texto: 'La entrega del TP 1 es el viernes 17/10.' }

    await round()

    expect(db.get('SELECT rol, texto FROM mensajes WHERE id = ?', ['70002'])).toEqual({
      rol: 'Tutor/a',
      texto: 'La entrega del TP 1 es el viernes 17/10.'
    })
  })

  it('lo que ya estaba en la primera lectura se abre para buscar plazos, pero sigue siendo lo previo', async () => {
    await round()

    expect(pages.opened.filter((p) => p.startsWith('mensaje ') || p.startsWith('tema '))).toEqual(['mensaje 70001', 'tema 80001'])
    expect(db.get('SELECT texto, previo FROM mensajes WHERE id = ?', ['70001'])).toEqual({ texto: 'Texto del mensaje', previo: 1 })

    pages.opened = []
    now = new Date(now.getTime() + 20 * 60_000)
    await round()
    expect(pages.opened).toEqual(['principal'])
  })

  it('las publicaciones de un tema de lo previo no son novedad aunque su fecha no coincida con la del tema', async () => {
    pages.topics['1001'] = [tema('80001', 3, '2026-10-10T10:00:00')]
    pages.posts['80001'] = [post('91', 'Tutor/a', 'La entrega es el 24/10.')]

    await round()

    expect(db.all('SELECT id, previo FROM foro_publicaciones')).toEqual([{ id: '91', previo: 1 }])
  })

  it('de lo previo abre solo lo de la última semana', async () => {
    pages.inboxes['1001'] = [{ ...mensaje('70002'), fecha: '2026-10-08' }, { ...mensaje('70001'), fecha: '2026-10-06' }]
    pages.topics['1001'] = [tema('80001', 3, '2026-10-06T10:00:00')]
    pages.practicasOf['1001'] = [{ ...practica('90001'), entrega: '2026-10-05T21:05:40' }]

    await round()

    expect(pages.opened.filter((p) => /^(mensaje|tema|practica) /.test(p))).toEqual(['mensaje 70002'])
  })

  it(`de lo previo abre como mucho ${MAX_PREVIO_PER_ROUND} por vuelta, y después de lo nuevo`, async () => {
    const viejos = Array.from({ length: 6 }, (_, i) => ({ ...mensaje(String(70100 + i)), leido: true }))
    pages.inboxes['1001'] = viejos
    await round()
    expect(pages.opened.filter((p) => p.startsWith('mensaje '))).toHaveLength(MAX_PREVIO_PER_ROUND)

    pages.opened = []
    now = new Date(now.getTime() + 20 * 60_000)
    pages.comisiones[0] = comision('1001', '2001', 1)
    pages.inboxes['1001'] = [{ ...mensaje('70200'), fecha: '2026-10-14' }, ...viejos]
    await round()

    expect(pages.opened.filter((p) => p.startsWith('mensaje '))).toEqual(['mensaje 70200', 'mensaje 70101', 'mensaje 70100'])
  })

  it('de un tema guarda solo las publicaciones de docentes, y no lo vuelve a abrir si no cambia', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 0, 1)
    pages.topics['1001'] = [{ ...tema('80001', 5, '2026-10-14T09:30:00'), sinLeer: 1 }]
    pages.posts['80001'] = [post('91', 'Tutor/a', 'El parcial pasa al 24/10.'), post('92', 'Alumno/a', '¿A qué hora?')]
    await round()
    pages.opened = []

    pages.comisiones[0] = comision('1001', '2001', 0, 0)
    await round()

    expect(db.all('SELECT id, autor, texto FROM foro_publicaciones')).toEqual([
      { id: '91', autor: 'Docente, Ana', texto: 'El parcial pasa al 24/10.' }
    ])
    expect(pages.opened).toEqual(['principal'])
  })

  it(`abre como mucho ${MAX_OPENS_PER_ROUND} por vuelta y deja el resto para las siguientes`, async () => {
    await afterFirstRound()
    const nuevos = Array.from({ length: 12 }, (_, i) => mensaje(String(71000 + i)))
    pages.comisiones[0] = comision('1001', '2001', 12)
    pages.inboxes['1001'] = nuevos

    await round()
    expect(pages.opened.filter((p) => p.startsWith('mensaje '))).toHaveLength(MAX_OPENS_PER_ROUND)
    pages.opened = []

    pages.comisiones[0] = comision('1001', '2001', 2)
    now = new Date(now.getTime() + 20 * 60_000)
    await round()

    expect(pages.opened).toEqual(['principal', 'mensaje 71001', 'mensaje 71000'])
  })

  it('si un mensaje no se puede abrir, sigue con el resto y lo reintenta en la vuelta siguiente', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 2)
    pages.inboxes['1001'] = [mensaje('70003'), mensaje('70002'), mensaje('70001')]
    pages.failing = 'mensaje 70003'

    const error = await round().catch((err: unknown) => err)

    expect((error as IncompleteRoundError).fallidas).toEqual([
      'mensaje 70003 de Materia 1001 (No se pudo leer la página de MIeL: la página cambió)'
    ])
    expect(pages.opened).toContain('mensaje 70002')

    pages.failing = null
    pages.opened = []
    await round()
    expect(pages.opened).toContain('mensaje 70003')
  })

  it(`deja de abrir un mensaje que falló ${MAX_OPEN_ATTEMPTS} veces, sin frenar a los demás`, async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 1)
    pages.inboxes['1001'] = [mensaje('70003'), mensaje('70001')]
    pages.failing = 'mensaje 70003'
    for (let i = 0; i < MAX_OPEN_ATTEMPTS; i++) await round().catch(() => undefined)
    expect(pages.opened.filter((p) => p === 'mensaje 70003')).toHaveLength(MAX_OPEN_ATTEMPTS)

    pages.opened = []
    pages.comisiones[0] = comision('1001', '2001', 2)
    pages.inboxes['1001'] = [mensaje('70004'), mensaje('70003'), mensaje('70001')]
    await round()

    expect(pages.opened).toEqual(['principal', 'mensajes 1001', 'mensaje 70004'])
  })

  it('un corte de la vuelta no cuenta como intento fallido', async () => {
    await afterFirstRound()
    pages.comisiones[0] = comision('1001', '2001', 1)
    pages.inboxes['1001'] = [mensaje('70003'), mensaje('70001')]
    pages.braking = 'mensaje 70003'
    for (let i = 0; i < MAX_OPEN_ATTEMPTS; i++) await round().catch(() => undefined)

    pages.braking = null
    pages.opened = []
    await round()

    expect(pages.opened).toContain('mensaje 70003')
  })
})
