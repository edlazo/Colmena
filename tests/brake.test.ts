import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Brake, BrakeError, BRAKE_LIMITS, LOGIN_PATH, type BrakeData, type BrakeStore } from '../src/core/brake/brake'
import type { MielRequest } from '../src/core/miel/session'
import type { BrakeState } from '../src/shared/brake'

const MINUTE = 60_000

class MemoryBrakeStore implements BrakeStore {
  data: BrakeData | null = null
  saves = 0
  fails = false
  load = async (): Promise<BrakeData | null> => (this.data ? structuredClone(this.data) : null)
  save = async (data: BrakeData): Promise<void> => {
    if (this.fails) throw new Error('disco lleno')
    this.saves++
    this.data = structuredClone(data)
  }
}

const page = (path: string): MielRequest => ({ method: 'GET', path })
const login: MielRequest = { method: 'POST', path: LOGIN_PATH, form: { usuario: 'u', clave: 'secreta' }, ajax: 'json' }

let store: MemoryBrakeStore
let states: BrakeState[]

async function open() {
  const brake = await Brake.open(store)
  brake.onChange((s) => states.push(s))
  return brake
}

/** Pide `n` páginas distintas. */
async function admitMany(brake: Brake, n: number, prefix = '/pagina/') {
  for (let i = 0; i < n; i++) await brake.admit(page(`${prefix}${i}`))
}

beforeEach(() => {
  vi.useFakeTimers()
  vi.setSystemTime(new Date(2026, 9, 14, 10, 0))
  store = new MemoryBrakeStore()
  states = []
})

afterEach(() => {
  vi.useRealTimers()
})

describe('en marcha', () => {
  it('deja salir las peticiones y cuenta las del día', async () => {
    const brake = await open()

    await admitMany(brake, 3)

    expect(brake.getState()).toEqual({ status: 'running' })
    expect(store.data).toMatchObject({ day: '2026-10-14', dayCount: 3 })
  })

  it('el conteo diario vuelve a cero al día siguiente', async () => {
    const brake = await open()
    await admitMany(brake, 5)

    vi.setSystemTime(new Date(2026, 9, 15, 7, 10))
    await brake.admit(page('/principal/interno/'))

    expect(store.data).toMatchObject({ day: '2026-10-15', dayCount: 1 })
  })
})

describe('frenado', () => {
  it('no deja salir nada y sigue frenado aunque la app se cierre y se vuelva a abrir', async () => {
    const first = await open()
    await first.trip('Lo detuviste con "Detener todo".')

    const second = await open()

    await expect(second.admit(page('/'))).rejects.toThrow(BrakeError)
    expect(second.getState()).toMatchObject({ status: 'stopped', motivo: 'Lo detuviste con "Detener todo".', until: null })
  })

  it('corta las peticiones que estaban en camino', async () => {
    const brake = await open()
    const inFlight = brake.signal

    await brake.trip('Lo detuviste con "Detener todo".')

    expect(inFlight.aborted).toBe(true)
    expect(inFlight.reason).toBeInstanceOf(BrakeError)
    expect(brake.signal.aborted).toBe(false)
  })

  it('"Reanudar" vuelve a dejar salir peticiones y avisa el cambio', async () => {
    const brake = await open()
    await brake.trip('Lo detuviste con "Detener todo".')

    await brake.resume()

    await expect(brake.admit(page('/'))).resolves.toBeUndefined()
    expect(states.map((s) => s.status)).toEqual(['stopped', 'running'])
  })
})

describe('límites', () => {
  it(`más de ${BRAKE_LIMITS.loginsPerHour} inicios de sesión en una hora frenan antes de mandar el tercero`, async () => {
    const brake = await open()
    await brake.admit(login)
    vi.setSystemTime(new Date(2026, 9, 14, 10, 30))
    await brake.admit(login)

    await expect(brake.admit(login)).rejects.toThrow('Hubo más de 2 inicios de sesión en una hora.')
    expect(brake.getState()).toMatchObject({ status: 'stopped', until: null })
  })

  it('después de "Reanudar" se puede volver a iniciar sesión', async () => {
    const brake = await open()
    await brake.admit(login)
    await brake.admit(login)
    await brake.admit(login).catch(() => {})

    await brake.resume()

    await expect(brake.admit(login)).resolves.toBeUndefined()
  })

  it('los inicios de sesión de hace más de una hora no cuentan', async () => {
    const brake = await open()
    await brake.admit(login)
    await brake.admit(login)

    vi.setSystemTime(new Date(2026, 9, 14, 11, 1))

    await expect(brake.admit(login)).resolves.toBeUndefined()
  })

  it(`la misma página más de ${BRAKE_LIMITS.samePagePerRound} veces en una vuelta frena; fuera de una vuelta, no`, async () => {
    const brake = await open()
    for (let i = 0; i < 5; i++) await brake.admit(page('/principal/event/isLogged/?_=1'))

    brake.beginRound()
    for (let i = 0; i < 3; i++) await brake.admit(page(`/principal/interno/?_=${i}`))

    await expect(brake.admit(page('/principal/interno/'))).rejects.toThrow('la misma página más de 3 veces')
  })

  it('lo que pide el usuario durante una vuelta no cuenta para la vuelta, sí para el día', async () => {
    const brake = await open()
    brake.beginRound()
    for (let i = 0; i < 3; i++) await brake.admit(page('/portafolio/entregas/comision/1001/id/90001'))
    for (let i = 0; i < 5; i++) await brake.admit({ ...page('/portafolio/entregas/comision/1001/id/90001'), manual: true })
    await admitMany(brake, 37)

    // La vuelta lleva 40 propias: la próxima suya frena, aunque antes salieron 5 del usuario.
    await expect(brake.admit(page('/otra'))).rejects.toThrow('Una vuelta pasó las 40 peticiones.')
  })

  it('dice cuántas peticiones le quedan a la vuelta en curso', async () => {
    const brake = await open()
    expect(brake.roundRoom()).toBe(BRAKE_LIMITS.perRound)

    brake.beginRound()
    await admitMany(brake, 37)
    await brake.admit({ ...page('/otra'), manual: true })
    expect(brake.roundRoom()).toBe(3)
  })

  it(`más de ${BRAKE_LIMITS.perRound} peticiones en una vuelta frenan hasta el día siguiente`, async () => {
    const brake = await open()
    brake.beginRound()
    await admitMany(brake, 40)

    await expect(brake.admit(page('/otra'))).rejects.toThrow('Una vuelta pasó las 40 peticiones.')
    expect(brake.getState()).toMatchObject({ status: 'stopped', until: new Date(2026, 9, 15).toISOString() })
  })

  it(`más de ${BRAKE_LIMITS.perDay} peticiones en un día frenan hasta el día siguiente, y ahí se levanta solo`, async () => {
    const brake = await open()
    for (let round = 0; round < 10; round++) {
      brake.beginRound()
      await admitMany(brake, 30, `/vuelta${round}/`)
      brake.endRound()
    }

    await expect(brake.admit(page('/otra'))).rejects.toThrow('Se llegó a 300 peticiones en el día.')

    await vi.advanceTimersByTimeAsync(14 * 60 * MINUTE)
    expect(brake.getState()).toEqual({ status: 'running' })
    expect(states.at(-1)).toEqual({ status: 'running' })
    await expect(brake.admit(page('/'))).resolves.toBeUndefined()
  })
})

describe('primera bajada del material', () => {
  const descarga = (id: number): MielRequest => ({
    method: 'GET',
    path: `/contenido/event/descargarElemento/comision/1001/a/a.pdf/id/${id}`,
    download: true,
    firstDownload: true
  })

  it('lleva su propia cuenta: no suma a la del día ni a la de la vuelta', async () => {
    const brake = await open()
    brake.beginRound()
    for (let i = 0; i < 60; i++) await brake.admit(descarga(i))
    await admitMany(brake, 40)
    await brake.endRound()

    expect(brake.getState()).toEqual({ status: 'running' })
    expect(store.data).toMatchObject({ dayCount: 40, firstDownloads: 60 })
  })

  it(`más de ${BRAKE_LIMITS.firstDownloadsPerDay} descargas en un día frenan todo hasta el día siguiente, y ahí vuelve a cero`, async () => {
    const brake = await open()
    for (let i = 0; i < 500; i++) await brake.admit(descarga(i))

    await expect(brake.admit(descarga(500))).rejects.toThrow('Se llegó a 500 descargas de material en el día.')
    expect(brake.getState()).toMatchObject({ status: 'stopped', until: new Date(2026, 9, 15).toISOString() })
    await expect(brake.admit(page('/principal/interno/'))).rejects.toThrow(BrakeError)

    await vi.advanceTimersByTimeAsync(14 * 60 * MINUTE)
    await brake.admit(descarga(501))
    expect(store.data).toMatchObject({ day: '2026-10-15', firstDownloads: 1 })
  })

  it('con el freno activado no sale', async () => {
    const brake = await open()
    await brake.trip('Lo detuviste con "Detener todo".')

    await expect(brake.admit(descarga(1))).rejects.toThrow(BrakeError)
  })
})

describe('errores', () => {
  it('3 errores seguidos hacen esperar 5 minutos; el cuarto, 15; el quinto frena', async () => {
    const brake = await open()
    await brake.record({ failed: true })
    await brake.record({ status: 500 })
    expect(brake.getState()).toEqual({ status: 'running' })

    await brake.record({ failed: true })
    expect(brake.getState()).toMatchObject({ status: 'cooling', until: new Date(2026, 9, 14, 10, 5).toISOString() })
    await expect(brake.admit(page('/'))).rejects.toThrow('se vuelve a intentar a las 10:05')

    await vi.advanceTimersByTimeAsync(5 * MINUTE)
    expect(brake.getState()).toEqual({ status: 'running' })
    await brake.record({ failed: true })
    expect(brake.getState()).toMatchObject({ status: 'cooling', until: new Date(2026, 9, 14, 10, 20).toISOString() })

    await vi.advanceTimersByTimeAsync(15 * MINUTE)
    await brake.record({ status: 502 })
    expect(brake.getState()).toMatchObject({ status: 'stopped', motivo: '5 errores seguidos al hablar con MIeL.', until: null })
  })

  it('una respuesta correcta vuelve a cero los errores seguidos', async () => {
    const brake = await open()
    await brake.record({ failed: true })
    await brake.record({ failed: true })
    await brake.record({ status: 200 })

    await brake.record({ failed: true })

    expect(brake.getState()).toEqual({ status: 'running' })
  })

  it.each([
    [429, 'MIeL respondió 429 (demasiadas peticiones).'],
    [503, 'MIeL respondió 503 (servicio no disponible).']
  ])('MIeL respondiendo %i frena en el acto', async (status, motivo) => {
    const brake = await open()

    await brake.record({ status })

    expect(brake.getState()).toMatchObject({ status: 'stopped', motivo, until: null })
  })
})

describe('cambios de la revisión', () => {
  it('un 404 no cuenta como error de MIeL', async () => {
    const brake = await open()

    for (let i = 0; i < 5; i++) await brake.record({ status: 404 })

    expect(brake.getState()).toEqual({ status: 'running' })
  })

  it('"Detener todo" funciona durante la pausa por errores, y ya no se levanta solo', async () => {
    const brake = await open()
    for (let i = 0; i < 3; i++) await brake.record({ failed: true })
    expect(brake.getState().status).toBe('cooling')

    await brake.trip('Lo detuviste con "Detener todo".')
    await vi.advanceTimersByTimeAsync(60 * MINUTE)

    expect(brake.getState()).toMatchObject({ status: 'stopped', until: null })
  })

  it('dentro de una vuelta guarda los conteos una sola vez, al terminarla', async () => {
    const brake = await open()
    const before = store.saves

    brake.beginRound()
    await admitMany(brake, 10)
    expect(store.saves).toBe(before)
    await brake.endRound()

    expect(store.saves).toBe(before + 1)
    expect(store.data?.dayCount).toBe(10)
  })

  it('un inicio de sesión dentro de una vuelta se guarda enseguida', async () => {
    const brake = await open()
    brake.beginRound()

    await brake.admit(login)

    expect(store.data?.logins).toHaveLength(1)
  })

  it('si no puede guardar su estado, avisa', async () => {
    const errors: unknown[] = []
    const brake = await Brake.open(store, { onSaveError: (err) => errors.push(err) })
    store.fails = true

    await brake.trip('Lo detuviste con "Detener todo".')

    expect(errors).toHaveLength(1)
    expect(brake.getState().status).toBe('stopped')
  })
})
