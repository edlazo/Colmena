import { describe, expect, it } from 'vitest'
import { AuthService } from '../src/core/auth/auth-service'
import type { Credentials } from '../src/core/auth/credential-store'
import { MielClient } from '../src/core/miel/client'
import type { AuthState, SitioMiel } from '../src/shared/auth'
import { FakeMiel, MemoryAccountData, MemoryCredentialStore } from './fakes'

function setup(saved: Credentials | null = null, sites: SitioMiel[] = []) {
  const miel = new FakeMiel()
  const store = new MemoryCredentialStore(saved)
  const data = new MemoryAccountData()
  const auth = new AuthService(new MielClient(miel), miel, store, data, (sitio) => sites.push(sitio))
  const states: AuthState[] = []
  auth.onChange((s) => states.push(s))
  return { miel, store, data, auth, states }
}

describe('nombre de la persona', () => {
  it('llega después de la primera vuelta: la sesión lo suma y avisa una sola vez', async () => {
    const { data, auth, states } = setup()
    await auth.signIn('alumno', 'correcta')

    data.name = 'PRUEBA, ALUMNO'
    auth.refreshNombre()
    auth.refreshNombre()

    expect(auth.getState()).toEqual({ status: 'signedIn', usuario: 'alumno', nombre: 'PRUEBA, ALUMNO' })
    expect(states.map((s) => s.status)).toEqual(['signingIn', 'signedIn', 'signedIn'])
  })
})

describe('MIeL Ingreso', () => {
  it('entrar al de ingreso apunta la sesión ahí antes de hablar con MIeL, guarda el sitio y es otra cuenta', async () => {
    const sites: SitioMiel[] = []
    const { store, data, auth } = setup(null, sites)
    await auth.signIn('alumno', 'correcta')

    await auth.signIn('alumno', 'correcta', 'ingreso')

    expect(sites).toEqual(['miel', 'ingreso'])
    expect(store.saved).toEqual({ usuario: 'alumno', clave: 'correcta', sitio: 'ingreso' })
    // El mismo usuario en el otro MIeL: los datos de la carrera se borran antes de usar la base.
    expect(data.owner).toBe('ingreso:alumno')
    expect(data.wipes).toBe(1)
  })

  it('al abrir la app vuelve al MIeL de la cuenta guardada', async () => {
    const sites: SitioMiel[] = []
    const { data, auth } = setup({ usuario: 'alumno', clave: 'correcta', sitio: 'ingreso' }, sites)

    expect((await auth.resume()).status).toBe('signedIn')
    expect(sites).toEqual(['ingreso'])
    expect(data.owner).toBe('ingreso:alumno')
  })
})

describe('signIn', () => {
  it('guarda las credenciales y la sesión cuando MIeL acepta', async () => {
    const { miel, store, auth, states } = setup()

    const state = await auth.signIn('alumno', 'correcta')

    expect(state).toEqual({ status: 'signedIn', usuario: 'alumno' })
    expect(states.map((s) => s.status)).toEqual(['signingIn', 'signedIn'])
    expect(store.saved).toEqual({ usuario: 'alumno', clave: 'correcta', sitio: 'miel' })
    expect(miel.persisted).toBe(1)
  })

  it('carga la portada antes del formulario y marca "mantener sesión activa"', async () => {
    const { miel, auth } = setup()

    await auth.signIn('alumno', 'correcta')

    expect(miel.requests.map((r) => `${r.method} ${r.path}`)).toEqual(['GET /', 'POST /principal/event/login/'])
    expect(miel.logins[0]?.form).toEqual({ usuario: 'alumno', clave: 'correcta', recordar: 'on' })
  })

  it('no guarda nada cuando MIeL rechaza, y hace un solo intento', async () => {
    const { miel, store, auth } = setup()

    const state = await auth.signIn('alumno', 'incorrecta')

    expect(state).toEqual({ status: 'rejected', usuario: 'alumno', manual: true })
    expect(store.saved).toBeNull()
    expect(miel.logins).toHaveLength(1)
    expect(miel.persisted).toBe(0)
  })

  it('informa el usuario bloqueado', async () => {
    const { store, auth } = setup()

    const state = await auth.signIn('bloqueado', 'cualquiera')

    expect(state).toEqual({ status: 'blocked', usuario: 'bloqueado' })
    expect(store.saved).toBeNull()
  })

  it('vuelve al formulario con el motivo si no hay conexión', async () => {
    const { miel, store, auth } = setup()
    miel.down = true

    const state = await auth.signIn('alumno', 'correcta')

    expect(state).toEqual({ status: 'signedOut', detalle: 'No se pudo conectar con MIeL' })
    expect(store.saved).toBeNull()
  })

  it('si la portada no carga, no envía el formulario', async () => {
    const { miel, store, auth } = setup()
    miel.pageStatus = 503

    const state = await auth.signIn('alumno', 'correcta')

    expect(state).toEqual({ status: 'signedOut', detalle: 'La portada de MIeL respondió 503' })
    expect(miel.logins).toHaveLength(0)
    expect(store.saved).toBeNull()
  })

  it('no manda dos inicios de sesión a la vez', async () => {
    const { miel, auth } = setup()

    await Promise.all([auth.signIn('alumno', 'correcta'), auth.signIn('alumno', 'correcta')])

    expect(miel.logins).toHaveLength(1)
  })
})

describe('resume', () => {
  it('sin credenciales guardadas no le pide nada a MIeL', async () => {
    const { miel, auth } = setup()

    expect(await auth.resume()).toEqual({ status: 'signedOut' })
    expect(miel.requests).toHaveLength(0)
  })

  it('al reabrir la app reutiliza la sesión viva: abre la portada y consulta, sin volver a entrar', async () => {
    const { miel, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.reopenApp()

    const state = await auth.resume()

    expect(state).toEqual({ status: 'signedIn', usuario: 'alumno' })
    expect(miel.requests.map((r) => `${r.method} ${r.path}`)).toEqual(['GET /', 'GET /principal/event/isLogged/'])
  })

  it('con la portada ya abierta no la vuelve a cargar', async () => {
    const { miel, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.requests.length = 0

    await auth.resume()

    expect(miel.requests.map((r) => r.path)).toEqual(['/principal/event/isLogged/'])
  })

  it('vuelve a entrar una sola vez cuando la sesión venció', async () => {
    const { miel, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.expire()
    miel.reopenApp()

    const state = await auth.resume()

    expect(state).toEqual({ status: 'signedIn', usuario: 'alumno' })
    expect(miel.requests.map((r) => `${r.method} ${r.path}`)).toEqual([
      'GET /',
      'GET /principal/event/isLogged/',
      'POST /principal/event/login/'
    ])
  })

  it('si MIeL rechaza las credenciales guardadas, las borra y no reintenta nunca', async () => {
    const { miel, store, auth } = setup({ usuario: 'alumno', clave: 'vieja', sitio: 'miel' })

    expect(await auth.resume()).toEqual({ status: 'rejected', usuario: 'alumno', manual: false })
    expect(store.saved).toBeNull()

    await auth.resume()
    await auth.resume()
    expect(miel.logins).toHaveLength(1)
  })

  it('sin conexión conserva las credenciales para reintentar después', async () => {
    const { miel, store, auth } = setup({ usuario: 'alumno', clave: 'correcta', sitio: 'miel' })
    miel.down = true

    expect(await auth.resume()).toEqual({
      status: 'offline',
      usuario: 'alumno',
      detalle: 'No se pudo conectar con MIeL'
    })
    expect(store.saved).not.toBeNull()

    miel.down = false
    expect(await auth.resume()).toEqual({ status: 'signedIn', usuario: 'alumno' })
  })

  it('si la portada no carga al reabrir, no consulta ni vuelve a entrar, y conserva las credenciales', async () => {
    const { miel, store, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.reopenApp()
    miel.pageStatus = 503

    const state = await auth.resume()

    expect(state).toEqual({ status: 'offline', usuario: 'alumno', detalle: 'La portada de MIeL respondió 503' })
    expect(miel.requests.map((r) => `${r.method} ${r.path}`)).toEqual(['GET /'])
    expect(store.saved).not.toBeNull()

    miel.pageStatus = 200
    expect(await auth.resume()).toEqual({ status: 'signedIn', usuario: 'alumno' })
  })
})

describe('signOut', () => {
  it('borra credenciales, sesión y datos de la cuenta', async () => {
    const { miel, store, data, auth } = setup()
    await auth.signIn('alumno', 'correcta')

    expect(await auth.signOut()).toEqual({ status: 'signedOut' })
    expect(store.saved).toBeNull()
    expect(await miel.hasCookies()).toBe(false)
    expect(data.wipes).toBe(1)
  })

  it('si no se pueden borrar los datos, la sesión queda cerrada igual y lo avisa', async () => {
    const { store, data, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    data.failWipe = true

    const state = await auth.signOut()

    expect(state).toEqual({
      status: 'signedOut',
      detalle: 'La sesión se cerró, pero no se pudo borrar todo de esta PC: Error interno: el archivo está en uso'
    })
    expect(auth.getState()).toEqual(state)
    expect(store.saved).toBeNull()
  })
})

describe('datos de la cuenta', () => {
  it('quedan a nombre del usuario que inició sesión', async () => {
    const { data, auth } = setup()

    await auth.signIn('alumno', 'correcta')

    expect(data.owner).toBe('alumno')
    expect(data.wipes).toBe(0)
  })

  it('la misma cuenta escrita con otras mayúsculas no borra los datos', async () => {
    const { data, auth } = setup()
    data.owner = 'ALUMNO'

    await auth.signIn('alumno', 'correcta')

    expect(data.wipes).toBe(0)
  })

  it('quedan a nombre del usuario también al retomar una sesión viva', async () => {
    const { miel, data, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.reopenApp()
    data.owner = null

    await auth.resume()

    expect(miel.logins).toHaveLength(0)
    expect(data.owner).toBe('alumno')
  })

  it('se conservan si MIeL rechaza las credenciales guardadas', async () => {
    const { miel, data, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.valid = { usuario: 'alumno', clave: 'nueva', sitio: 'miel' }
    miel.expire()
    miel.reopenApp()

    expect((await auth.resume()).status).toBe('rejected')
    expect(data.owner).toBe('alumno')
    expect(data.wipes).toBe(0)
  })

  it('se borran cuando después de un rechazo entra otra cuenta', async () => {
    const { miel, data, auth } = setup()
    await auth.signIn('alumno', 'correcta')
    miel.valid = { usuario: 'otra', clave: 'clave', sitio: 'miel' }
    miel.expire()
    miel.reopenApp()
    await auth.resume()

    await auth.signIn('otra', 'clave')

    expect(data.owner).toBe('otra')
    expect(data.wipes).toBe(1)
  })
})
