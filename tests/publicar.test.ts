import { describe, expect, it } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { missingGoogleEnv, prepareRelease, publishRelease } from '../scripts/publicar.mjs'

type Release = { id: number; tag_name: string; draft: boolean }

/** GitHub de mentira: devuelve las releases cargadas y anota cada pedido. */
function fakeGithub(releases: Release[]) {
  const calls: string[] = []
  const fetchFn = async (url: string, init: { method: string; body?: string }) => {
    calls.push(`${init.method} ${url.replace('https://api.github.com', '')}${init.body ? ` ${init.body}` : ''}`)
    const body = init.body ? JSON.parse(init.body) : null
    const json = init.method === 'GET' ? releases : init.method === 'POST' ? { id: 9, ...body } : { id: 9, tag_name: 'v0.2.2', draft: false }
    return { ok: true, status: 200, json: async () => json, text: async () => '' }
  }
  return { calls, fetchFn }
}

const options = { token: 't', owner: 'edlazo', repo: 'colmena-releases', version: '0.2.2' }

describe('publicar', () => {
  it('crea la release como borrador antes de subir nada, y la publica al final', async () => {
    const gh = fakeGithub([{ id: 1, tag_name: 'v0.2.1', draft: false }])

    const release = await prepareRelease({ ...options, fetchFn: gh.fetchFn })
    await publishRelease({ ...options, fetchFn: gh.fetchFn, release })

    expect(gh.calls).toEqual([
      'GET /repos/edlazo/colmena-releases/releases?per_page=100',
      'POST /repos/edlazo/colmena-releases/releases {"tag_name":"v0.2.2","name":"0.2.2","draft":true}',
      'PATCH /repos/edlazo/colmena-releases/releases/9 {"draft":false}'
    ])
  })

  it('si la release ya existe (una publicación cortada a medias), la reusa y no crea otra', async () => {
    const gh = fakeGithub([{ id: 5, tag_name: 'v0.2.2', draft: true }])

    const release = await prepareRelease({ ...options, fetchFn: gh.fetchFn })

    expect(release.id).toBe(5)
    expect(gh.calls).toHaveLength(1)
  })

  it('no vuelve a publicar una versión ya publicada: hay que subir la versión antes', async () => {
    const gh = fakeGithub([{ id: 5, tag_name: 'v0.2.2', draft: false }])

    await expect(prepareRelease({ ...options, fetchFn: gh.fetchFn })).rejects.toThrow('La 0.2.2 ya está publicada: subí "version" en package.json.')
    expect(gh.calls).toHaveLength(1)
  })

  it('una que ya estaba publicada queda igual', async () => {
    const gh = fakeGithub([])

    await publishRelease({ ...options, fetchFn: gh.fetchFn, release: { id: 5, tag_name: 'v0.2.2', draft: false } })

    expect(gh.calls).toEqual([])
  })

  it('un error de GitHub corta con el estado y la respuesta', async () => {
    const fetchFn = async () => ({ ok: false, status: 401, json: async () => ({}), text: async () => 'Bad credentials' })

    await expect(prepareRelease({ ...options, fetchFn })).rejects.toThrow('GitHub respondió 401 a GET /repos/edlazo/colmena-releases/releases?per_page=100: Bad credentials')
  })
})

describe('las variables de Google al publicar', () => {
  it('no deja publicar una versión sin el cliente de Google', () => {
    expect(missingGoogleEnv({})).toEqual(['MAIN_VITE_GOOGLE_CLIENT_ID', 'MAIN_VITE_GOOGLE_CLIENT_SECRET'])
    expect(missingGoogleEnv({ MAIN_VITE_GOOGLE_CLIENT_ID: 'id', MAIN_VITE_GOOGLE_CLIENT_SECRET: 'secreto' })).toEqual([])
  })
})
