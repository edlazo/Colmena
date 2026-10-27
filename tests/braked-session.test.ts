import { beforeEach, describe, expect, it } from 'vitest'
import { Brake, BrakeError, LOGIN_PATH, type BrakeData, type BrakeStore } from '../src/core/brake/brake'
import { BrakedSession, type RequestLogEntry } from '../src/core/brake/braked-session'
import { MielError, type MielRequest, type MielResponse, type MielSession } from '../src/core/miel/session'
import { buildUpload } from '../src/core/miel/upload'

class MemoryBrakeStore implements BrakeStore {
  data: BrakeData | null = null
  load = async (): Promise<BrakeData | null> => this.data
  save = async (data: BrakeData): Promise<void> => void (this.data = data)
}

/** Sesión de mentira: responde lo que se le cargue, o queda colgada hasta que la corten. */
class InnerSession implements MielSession {
  readonly sent: MielRequest[] = []
  next: (() => Promise<MielResponse>) | null = null

  async request(req: MielRequest, signal?: AbortSignal): Promise<MielResponse> {
    this.sent.push(req)
    if (signal?.aborted) throw signal.reason
    if (this.next) return this.next()
    return new Promise((_resolve, reject) => {
      signal?.addEventListener('abort', () => reject(signal.reason), { once: true })
    })
  }

  currentPage = (): string | null => null
  hasCookies = async (): Promise<boolean> => true
  persist = async (): Promise<void> => {}
  clear = async (): Promise<void> => {}
}

let brake: Brake
let inner: InnerSession
let log: RequestLogEntry[]
let session: BrakedSession

beforeEach(async () => {
  brake = await Brake.open(new MemoryBrakeStore())
  inner = new InnerSession()
  log = []
  session = new BrakedSession(inner, brake, { add: async (entry) => void log.push(entry) })
})

/** Espera a que la petición llegue a la sesión de adentro. */
async function waitUntil(condition: () => boolean) {
  for (let i = 0; i < 100 && !condition(); i++) await new Promise((resolve) => setTimeout(resolve, 1))
  expect(condition()).toBe(true)
}

const results = () => log.map((e) => `${e.metodo} ${e.pagina} ${e.resultado} ${e.estado ?? '-'}`)

describe('BrakedSession', () => {
  it('una descarga pasa por el freno como cualquier petición y trae los bytes tal cual', async () => {
    const bytes = new Uint8Array([0x25, 0x50, 0x44, 0x46, 0xff, 0x00])
    inner.next = async () => ({ status: 200, body: '', bytes })

    const res = await session.request({ method: 'GET', path: '/contenido/event/descargarElemento/comision/1/a/x.pdf/id/2', download: true })

    expect(res.bytes).toEqual(bytes)
    expect(results()).toEqual(['GET /contenido/event/descargarElemento/comision/1/a/x.pdf/id/2 ok 200'])
  })

  it('deja pasar la petición y la anota sin parámetros', async () => {
    inner.next = async () => ({ status: 200, body: '1' })

    await session.request({ method: 'GET', path: '/principal/event/isLogged/?_=123', ajax: 'any' })

    expect(results()).toEqual(['GET /principal/event/isLogged/ ok 200'])
  })

  it('el registro nunca guarda el formulario, así que la contraseña no llega', async () => {
    inner.next = async () => ({ status: 200, body: '{"estado":0}' })

    await session.request({ method: 'POST', path: LOGIN_PATH, form: { usuario: 'alumno', clave: 'secreta' }, ajax: 'json' })

    expect(JSON.stringify(log)).not.toContain('secreta')
    expect(JSON.stringify(log)).not.toContain('alumno')
  })

  it('con el freno activado no manda nada y lo anota como frenada', async () => {
    await brake.trip('Lo detuviste con "Detener todo".')

    await expect(session.request({ method: 'GET', path: '/principal/interno/' })).rejects.toBeInstanceOf(BrakeError)
    expect(inner.sent).toEqual([])
    expect(results()).toEqual(['GET /principal/interno/ frenada -'])
  })

  it('si el freno salta con una petición en camino, la corta', async () => {
    const pending = session.request({ method: 'GET', path: '/principal/interno/' })
    await waitUntil(() => inner.sent.length === 1)

    await brake.trip('Lo detuviste con "Detener todo".')

    await expect(pending).rejects.toThrow('Freno de emergencia activado: Lo detuviste con "Detener todo".')
    expect(results()).toEqual(['GET /principal/interno/ cortada -'])
  })

  it('una entrega en camino no se corta: un archivo a medio subir no se sabe cómo queda en MIeL', async () => {
    let answer!: (res: MielResponse) => void
    inner.next = () => new Promise((resolve) => (answer = resolve))
    const upload = buildUpload({ codPractica: '90001' }, { field: 'archivo', name: 'tp.pdf', data: new Uint8Array([1]) })
    const pending = session.request({ method: 'POST', path: '/portafolio/event/nuevaEntrega/comision/1001', upload, manual: true })
    await waitUntil(() => inner.sent.length === 1)

    await brake.trip('Lo detuviste con "Detener todo".')
    answer({ status: 200, body: '<html></html>' })

    await expect(pending).resolves.toEqual({ status: 200, body: '<html></html>' })
    expect(results()).toEqual(['POST /portafolio/event/nuevaEntrega/comision/1001 ok 200'])
  })

  it('con el freno activado, una entrega no sale', async () => {
    await brake.trip('Lo detuviste con "Detener todo".')
    const upload = buildUpload({}, { field: 'archivo', name: 'tp.pdf', data: new Uint8Array([1]) })

    await expect(session.request({ method: 'POST', path: '/portafolio/event/nuevaEntrega/comision/1001', upload, manual: true })).rejects.toBeInstanceOf(BrakeError)
    expect(inner.sent).toEqual([])
  })

  it('si el freno salta mientras se autoriza una petición, esa petición no sale', async () => {
    const pending = session.request({ method: 'GET', path: '/principal/interno/' })

    await brake.trip('Lo detuviste con "Detener todo".')

    await expect(pending).rejects.toBeInstanceOf(BrakeError)
    expect(inner.sent).toEqual([])
  })

  it('una petición cortada por quien la pidió no cuenta como error', async () => {
    const abort = new AbortController()
    const pending = session.request({ method: 'GET', path: '/principal/interno/' }, abort.signal)
    await waitUntil(() => inner.sent.length === 1)

    abort.abort()
    await expect(pending).rejects.toBeDefined()
    for (let i = 0; i < 3; i++) await session.request({ method: 'GET', path: '/x' }, AbortSignal.abort()).catch(() => {})

    expect(brake.getState()).toEqual({ status: 'running' })
  })

  it('los errores de conexión cuentan para el freno', async () => {
    inner.next = async () => {
      throw new MielError('network', 'No se pudo conectar con MIeL')
    }

    for (let i = 0; i < 3; i++) await session.request({ method: 'GET', path: `/p${i}` }).catch(() => {})

    expect(brake.getState().status).toBe('cooling')
    expect(results()).toEqual(['GET /p0 error -', 'GET /p1 error -', 'GET /p2 error -'])
  })

  it('una respuesta 503 frena y la siguiente petición ya no sale', async () => {
    inner.next = async () => ({ status: 503, body: '' })

    await session.request({ method: 'GET', path: '/principal/interno/' })

    await expect(session.request({ method: 'GET', path: '/calendario/calendario/' })).rejects.toBeInstanceOf(BrakeError)
    expect(inner.sent).toHaveLength(1)
  })
})
