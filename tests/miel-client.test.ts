import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { MielClient } from '../src/core/miel/client'
import { NotLoggedInError } from '../src/core/miel/pages'
import { MielError, type MielRequest, type MielResponse, type MielSession } from '../src/core/miel/session'
import { buildUpload } from '../src/core/miel/upload'

function clientAnswering(response: MielResponse): MielClient {
  const session: MielSession = {
    request: async () => response,
    currentPage: () => '/',
    hasCookies: async () => true,
    persist: async () => {},
    clear: async () => {}
  }
  return new MielClient(session)
}

describe('login', () => {
  it.each([
    ['{"estado":0}', 'ok'],
    ['{"estado":1}', 'rejected'],
    ['{"estado":2}', 'rejected'],
    ['{"estado":3}', 'blocked'],
    ['{"estado":"0"}', 'ok']
  ])('interpreta %s como %s', async (body, expected) => {
    expect(await clientAnswering({ status: 200, body }).login('u', 'c')).toBe(expected)
  })

  it.each([
    [200, '{"estado":9}'],
    [200, '<html>mantenimiento</html>'],
    [200, '{}'],
    [503, '']
  ])('falla ante una respuesta inesperada (%i %s)', async (status, body) => {
    await expect(clientAnswering({ status, body }).login('u', 'c')).rejects.toBeInstanceOf(MielError)
  })
})

describe('isLogged', () => {
  it('lee 1 y 0', async () => {
    expect(await clientAnswering({ status: 200, body: '1' }).isLogged()).toBe(true)
    expect(await clientAnswering({ status: 200, body: '0\n' }).isLogged()).toBe(false)
  })

  it('falla ante cualquier otra cosa', async () => {
    await expect(clientAnswering({ status: 200, body: '<html>' }).isLogged()).rejects.toBeInstanceOf(MielError)
  })
})

describe('descarga de material', () => {
  const PATH = '/contenido/event/descargarElemento/comision/1001/a/2001%5C_guia.pdf/id/70001'
  const pdf = new TextEncoder().encode('%PDF-1.4 contenido')

  it('pide el archivo como descarga, con el modo que le pasan, y devuelve los bytes', async () => {
    const asked: MielRequest[] = []
    const session: MielSession = {
      request: async (req) => (asked.push(req), { status: 200, body: '', bytes: pdf }),
      currentPage: () => '/',
      hasCookies: async () => true,
      persist: async () => {},
      clear: async () => {}
    }

    expect(await new MielClient(session).download(PATH, undefined, { firstDownload: true })).toEqual(pdf)
    expect(asked).toEqual([{ method: 'GET', path: PATH, download: true, firstDownload: true }])
  })

  it('si llega la página de ingreso en vez del archivo, avisa que la sesión venció', async () => {
    const login = new TextEncoder().encode('\n  <!doctype html><main><h1>Ingresar</h1><form id="formLogin"></form></main>')

    await expect(clientAnswering({ status: 200, body: '', bytes: login }).download(PATH)).rejects.toBeInstanceOf(NotLoggedInError)
  })

  it('una página web que no es el ingreso se guarda como archivo', async () => {
    const html = new TextEncoder().encode('<html><body>Apunte</body></html>')

    expect(await clientAnswering({ status: 200, body: '', bytes: html }).download(PATH)).toEqual(html)
  })

  it('falla ante otro estado o una dirección que no es de descarga de MIeL', async () => {
    await expect(clientAnswering({ status: 404, body: '' }).download(PATH)).rejects.toBeInstanceOf(MielError)
    await expect(clientAnswering({ status: 200, body: '', bytes: pdf }).download('/principal/interno/')).rejects.toBeInstanceOf(MielError)
    await expect(clientAnswering({ status: 200, body: '', bytes: pdf }).download('/contenido/event/descargarElemento/../../x')).rejects.toBeInstanceOf(MielError)
  })
})

describe('aviso de material abierto', () => {
  it('manda el mismo pedido que la página de MIeL, como pedido del usuario', async () => {
    const asked: MielRequest[] = []
    const session: MielSession = {
      request: async (req) => (asked.push(req), { status: 200, body: '' }),
      currentPage: () => '/',
      hasCookies: async () => true,
      persist: async () => {},
      clear: async () => {}
    }

    await new MielClient(session).markOpened('1001', '70003')

    expect(asked).toEqual([
      { method: 'GET', path: '/contenido/event/marcarElementoDescargadoAjax/comision/1001?id=70003', ajax: 'any', manual: true }
    ])
  })
})

describe('formulario de entrega', () => {
  it('lo pide como pedido del usuario, para que no cuente en la vuelta en curso', async () => {
    const asked: MielRequest[] = []
    const html = readFileSync(join(process.cwd(), 'fixtures', 'miel', 'practica.html'), 'utf8')
    const session: MielSession = {
      request: async (req) => (asked.push(req), { status: 200, body: html }),
      currentPage: () => '/',
      hasCookies: async () => true,
      persist: async () => {},
      clear: async () => {}
    }

    expect(await new MielClient(session).deliveryPage('1001', '90001')).toMatchObject({ form: { codPractica: '90001' }, entregas: 1 })
    expect(asked).toEqual([{ method: 'GET', path: '/portafolio/entregas/comision/1001/id/90001', manual: true }])
  })
})

describe('entrega', () => {
  const upload = buildUpload({ codPractica: '90001' }, { field: 'archivo', name: 'tp.pdf', data: new Uint8Array([1]) })

  function clientRecording(response: MielResponse) {
    const asked: MielRequest[] = []
    const session: MielSession = {
      request: async (req) => (asked.push(req), response),
      currentPage: () => '/',
      hasCookies: async () => true,
      persist: async () => {},
      clear: async () => {}
    }
    return { asked, client: new MielClient(session) }
  }

  it('manda el formulario una sola vez, como pedido del usuario', async () => {
    const { asked, client } = clientRecording({ status: 200, body: '<html><main><h1>Entrega de prácticas</h1></main></html>' })

    await client.deliver('1001', upload)

    expect(asked).toEqual([{ method: 'POST', path: '/portafolio/event/nuevaEntrega/comision/1001', upload, manual: true }])
  })

  it('la práctica y la lista que se releen para comprobarla salen como pedidos del usuario', async () => {
    const page = (name: string) => readFileSync(join(process.cwd(), 'fixtures', 'miel', `${name}.html`), 'utf8')
    const practica = clientRecording({ status: 200, body: page('practica') })
    const practicas = clientRecording({ status: 200, body: page('practicas') })

    await practica.client.practica('1001', '90001', undefined, true)
    await practicas.client.practicas('1001', undefined, true)

    expect(practica.asked[0]).toMatchObject({ method: 'GET', manual: true })
    expect(practicas.asked[0]).toMatchObject({ method: 'GET', manual: true })
  })

  it.each([
    ['un error de MIeL', { status: 500, body: '' }, /respondió 500/],
    ['la página de ingreso', { status: 200, body: '<html><form id="formLogin"></form></html>' }, /ingreso/]
  ])('ante %s falla sin volver a mandarlo', async (_caso, response, message) => {
    const { asked, client } = clientRecording(response)
    await expect(client.deliver('1001', upload)).rejects.toThrow(message)
    expect(asked).toHaveLength(1)
  })
})
