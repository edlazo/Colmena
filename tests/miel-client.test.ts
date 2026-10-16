import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { MielClient } from '../src/core/miel/client'
import { MielError, type MielRequest, type MielResponse, type MielSession } from '../src/core/miel/session'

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

    expect(await new MielClient(session).deliveryForm('1001', '90001')).toMatchObject({ codPractica: '90001' })
    expect(asked).toEqual([{ method: 'GET', path: '/portafolio/entregas/comision/1001/id/90001', manual: true }])
  })
})
