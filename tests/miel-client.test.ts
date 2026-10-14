import { describe, expect, it } from 'vitest'
import { MielClient } from '../src/core/miel/client'
import { MielError, type MielResponse, type MielSession } from '../src/core/miel/session'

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
