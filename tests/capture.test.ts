import { mkdtemp, readdir, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import type { MielRequest, MielResponse, MielSession } from '../src/core/miel/session'
import { captureSamples, findComisionIds, type CaptureReport } from '../src/main/capture'

const MAIN = `<a href="https://miel.unlam.edu.ar/principal/comision/4321">Álgebra</a>
<a href="/principal/comision/8765">Física</a><a href="/mensajeria/entrada/comision/4321">2</a>`

/** Sesión que responde páginas fijas y anota lo que se le pidió. */
class StubSession implements MielSession {
  readonly requests: MielRequest[] = []
  pages: Record<string, MielResponse> = { '/principal/interno/': { status: 200, body: MAIN } }
  private page: string | null = null

  async request(req: MielRequest): Promise<MielResponse> {
    this.requests.push(req)
    const res = this.pages[req.path] ?? { status: 200, body: `<p>${req.path}</p>` }
    if (res.status === 200) this.page = `https://miel.unlam.edu.ar${req.path}`
    return res
  }

  currentPage = (): string | null => this.page
  hasCookies = async (): Promise<boolean> => true
  persist = async (): Promise<void> => {}
  clear = async (): Promise<void> => {}
}

let dir: string
let session: StubSession
let waits: number[]

const capture = (comision?: string) =>
  captureSamples({ session, dir, comision, random: () => 0.5, wait: async (ms) => void waits.push(ms) })

beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), 'muestras-'))
  session = new StubSession()
  waits = []
})

afterEach(async () => {
  await rm(dir, { recursive: true, force: true })
})

describe('findComisionIds', () => {
  it('devuelve los números de comisión sin repetir y en orden', () => {
    expect(findComisionIds(MAIN)).toEqual(['4321', '8765'])
    expect(findComisionIds('<p>sin enlaces</p>')).toEqual([])
  })
})

describe('captureSamples', () => {
  it('pide la página principal, las listas de la primera comisión y el calendario', async () => {
    const report = await capture()

    expect(session.requests.map((r) => `${r.method} ${r.path}`)).toEqual([
      'GET /principal/interno/',
      'GET /portafolio/practicas/comision/4321',
      'GET /mensajeria/entrada/comision/4321',
      'GET /forov2/temas/comision/4321',
      'GET /calendario/calendario/'
    ])
    expect(report.comisiones).toEqual(['4321', '8765'])
    expect(report.comision).toBe('4321')
  })

  it('son navegaciones, no pedidos del JavaScript del sitio', async () => {
    await capture()

    expect(session.requests.every((r) => r.ajax === undefined)).toBe(true)
  })

  it('espera entre 3 y 15 segundos antes de cada página', async () => {
    await capture()

    expect(waits).toEqual([9000, 9000, 9000, 9000, 9000])
  })

  it('guarda cada página y un resumen', async () => {
    await capture()

    expect((await readdir(dir)).sort()).toEqual([
      'calendario.html',
      'captura.json',
      'foro.html',
      'interno.html',
      'mensajes.html',
      'practicas.html'
    ])
    expect(await readFile(join(dir, 'interno.html'), 'utf8')).toBe(MAIN)
    const saved = JSON.parse(await readFile(join(dir, 'captura.json'), 'utf8')) as CaptureReport
    expect(saved.paginas.map((p) => [p.nombre, p.status])).toEqual([
      ['interno', 200],
      ['practicas', 200],
      ['mensajes', 200],
      ['foro', 200],
      ['calendario', 200]
    ])
    expect(saved.paginas[0]?.url).toBe('https://miel.unlam.edu.ar/principal/interno/')
  })

  it('permite elegir la comisión', async () => {
    const report = await capture('8765')

    expect(report.comision).toBe('8765')
    expect(session.requests[1]?.path).toBe('/portafolio/practicas/comision/8765')
  })

  it('si la página principal no carga, no pide nada más', async () => {
    session.pages['/principal/interno/'] = { status: 503, body: 'mantenimiento' }

    const report = await capture()

    expect(session.requests).toHaveLength(1)
    expect(report.paginas).toEqual([
      { nombre: 'interno', path: '/principal/interno/', status: 503, url: null, bytes: 13 }
    ])
    expect(await readdir(dir)).toContain('captura.json')
  })

  it('sin comisiones a la vista captura igual el calendario', async () => {
    session.pages['/principal/interno/'] = { status: 200, body: '<p>sin materias</p>' }

    const report = await capture()

    expect(report.comision).toBeNull()
    expect(session.requests.map((r) => r.path)).toEqual(['/principal/interno/', '/calendario/calendario/'])
  })
})
