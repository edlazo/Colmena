import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { CHANNEL_TAG, checkKey, checkSource, installerUrl, manifest, prepareRelease, publishRelease, replaceAsset, uploadAsset } from '../scripts/publicar-rust.mjs'

type Release = { id: number; tag_name: string; draft: boolean; assets?: { id: number; name: string }[] }

/** GitHub de mentira: devuelve las releases cargadas y anota cada pedido. */
function fakeGithub(releases: Release[]) {
  const calls: string[] = []
  const fetchFn = async (url: string, init: { method: string; body?: string | Buffer }) => {
    const body = typeof init.body === 'string' ? ` ${init.body}` : init.body ? ` <${init.body.length} bytes>` : ''
    calls.push(`${init.method} ${url.replace(/https:\/\/(api|uploads)\.github\.com/, '')}${body}`)
    const page = Number(new URL(url).searchParams.get('page') ?? 1)
    const json = init.method === 'GET' ? releases.slice((page - 1) * 100, page * 100) : { id: 9, browser_download_url: 'https://github.com/descarga', draft: false }
    return { ok: true, status: init.method === 'DELETE' ? 204 : 200, json: async () => json, text: async () => '' }
  }
  return { calls, fetchFn }
}

describe('la clave de firma', () => {
  const dir = mkdtempSync(join(tmpdir(), 'colmena-clave-'))
  afterEach(() => {
    vi.unstubAllEnvs()
    rmSync(dir, { recursive: true, force: true })
  })

  it('con contraseña, se revisa que esté y que sea la de la clave', { timeout: 60_000 }, () => {
    const key = join(dir, 'prueba.key')
    expect(spawnSync(`npx tauri signer generate -w "${key}" -p de-prueba --ci`, { shell: true, stdio: 'ignore' }).status).toBe(0)

    vi.stubEnv('TAURI_SIGNING_PRIVATE_KEY_PASSWORD', undefined)
    expect(() => checkKey(key)).toThrow('TAURI_SIGNING_PRIVATE_KEY_PASSWORD')
    vi.stubEnv('TAURI_SIGNING_PRIVATE_KEY_PASSWORD', 'otra')
    expect(() => checkKey(key)).toThrow('TAURI_SIGNING_PRIVATE_KEY_PASSWORD')
    vi.stubEnv('TAURI_SIGNING_PRIVATE_KEY_PASSWORD', 'de-prueba')
    expect(() => checkKey(key)).not.toThrow()
  })
})

describe('publicar Colmena (Rust)', () => {
  it('la versión sale como prerelease que nunca es "la última", con el tag en su commit', async () => {
    const gh = fakeGithub([{ id: 1, tag_name: 'v0.2.8', draft: false }])

    const release = await prepareRelease({ fetchFn: gh.fetchFn, token: 't', tag: 'rust-v0.1.1', name: 'Colmena (Rust) 0.1.1', draft: true })
    await publishRelease({ fetchFn: gh.fetchFn, token: 't', release: { ...release, draft: true }, commit: 'abc123' })

    expect(gh.calls).toEqual([
      'GET /repos/edlazo/Colmena/releases?per_page=100&page=1',
      'POST /repos/edlazo/Colmena/releases {"tag_name":"rust-v0.1.1","name":"Colmena (Rust) 0.1.1","draft":true,"prerelease":true,"make_latest":"false"}',
      'PATCH /repos/edlazo/Colmena/releases/9 {"draft":false,"target_commitish":"abc123","prerelease":true,"make_latest":"false"}'
    ])
  })

  it('solo se publica un commit que está en GitHub y sin cambios aparte', async () => {
    const gh = fakeGithub([])
    const missing = async () => ({ ok: false, status: 422, json: async () => ({}), text: async () => 'No commit found' })

    await checkSource({ fetchFn: gh.fetchFn, token: 't', commit: 'abc123', changes: '' })
    expect(gh.calls).toEqual(['GET /repos/edlazo/Colmena/commits/abc123'])
    await expect(checkSource({ fetchFn: gh.fetchFn, token: 't', commit: 'abc123', changes: ' M README.md' })).rejects.toThrow('sin commitear')
    await expect(checkSource({ fetchFn: missing, token: 't', commit: 'abc123', changes: '' })).rejects.toThrow('abc123')
  })

  it('se publica en el canal que miran las del modo real, que no es el de las de modo espejo', () => {
    const endpoints = (file: string) => JSON.parse(readFileSync(`src-tauri/${file}`, 'utf8')).plugins.updater.endpoints

    expect(endpoints('tauri.real.conf.json')).toEqual([`https://github.com/edlazo/Colmena/releases/download/${CHANNEL_TAG}/latest.json`])
    expect(endpoints('tauri.conf.json')).toEqual(['https://github.com/edlazo/Colmena/releases/download/rust/latest.json'])
    expect(CHANNEL_TAG).not.toBe('rust')
  })

  it('el canal fijo ya creado se reusa, y su latest.json se reemplaza', async () => {
    const channel = { id: 7, tag_name: CHANNEL_TAG, draft: false, assets: [{ id: 3, name: 'latest.json' }] }
    const gh = fakeGithub([channel])

    const release = await prepareRelease({ fetchFn: gh.fetchFn, token: 't', tag: CHANNEL_TAG, name: 'canal', draft: false })
    await replaceAsset({ fetchFn: gh.fetchFn, token: 't', release, name: 'latest.json', data: '{"version":"0.1.1"}', contentType: 'application/json' })

    expect(gh.calls).toEqual([
      'GET /repos/edlazo/Colmena/releases?per_page=100&page=1',
      'POST /repos/edlazo/Colmena/releases/7/assets?name=latest.json.nuevo {"version":"0.1.1"}',
      'DELETE /repos/edlazo/Colmena/releases/assets/3',
      'PATCH /repos/edlazo/Colmena/releases/assets/9 {"name":"latest.json"}'
    ])
  })

  it('si el cambio de latest.json se cortó a la mitad, al volver a correrlo se completa', async () => {
    const gh = fakeGithub([])
    const channel = { id: 7, tag_name: CHANNEL_TAG, draft: false, assets: [{ id: 4, name: 'latest.json.nuevo' }] }

    await replaceAsset({ fetchFn: gh.fetchFn, token: 't', release: channel, name: 'latest.json', data: '{"version":"0.1.1"}', contentType: 'application/json' })

    expect(gh.calls).toEqual([
      'DELETE /repos/edlazo/Colmena/releases/assets/4',
      'POST /repos/edlazo/Colmena/releases/7/assets?name=latest.json.nuevo {"version":"0.1.1"}',
      'PATCH /repos/edlazo/Colmena/releases/assets/9 {"name":"latest.json"}'
    ])
  })

  it('el canal fijo se encuentra aunque haya más de 100 releases', async () => {
    const versions = Array.from({ length: 150 }, (_, i) => ({ id: 100 + i, tag_name: `v0.${i}.0`, draft: false }))
    const gh = fakeGithub([...versions, { id: 7, tag_name: CHANNEL_TAG, draft: false }])

    const release = await prepareRelease({ fetchFn: gh.fetchFn, token: 't', tag: CHANNEL_TAG, name: 'canal', draft: false })

    expect(release.id).toBe(7)
    expect(gh.calls).toEqual(['GET /repos/edlazo/Colmena/releases?per_page=100&page=1', 'GET /repos/edlazo/Colmena/releases?per_page=100&page=2'])
  })

  it('el instalador se sube tal cual', async () => {
    const gh = fakeGithub([])

    await uploadAsset({ fetchFn: gh.fetchFn, token: 't', release: { id: 9, assets: [] }, name: 'Colmena-Rust_0.1.1_x64-setup.exe', data: Buffer.from('MZ...'), contentType: 'application/octet-stream' })

    expect(gh.calls).toEqual(['POST /repos/edlazo/Colmena/releases/9/assets?name=Colmena-Rust_0.1.1_x64-setup.exe <5 bytes>'])
  })

  it('el instalador se baja de la release publicada, no de la dirección provisoria del borrador', () => {
    const published = { tag_name: 'rust-v0.3.0', assets: [{ browser_download_url: 'https://github.com/edlazo/Colmena/releases/download/untagged-1/x.exe' }] }

    expect(installerUrl(published, 'Colmena-Rust_0.3.0_x64-setup.exe')).toBe('https://github.com/edlazo/Colmena/releases/download/rust-v0.3.0/Colmena-Rust_0.3.0_x64-setup.exe')
  })

  it('el latest.json tiene la versión, la firma y el instalador para Windows de 64 bits', () => {
    expect(manifest({ version: '0.1.1', signature: 'firma', url: 'https://github.com/descarga', date: new Date('2026-11-25T12:00:00.000Z') })).toEqual({
      version: '0.1.1',
      notes: '',
      pub_date: '2026-11-25T12:00:00.000Z',
      platforms: { 'windows-x86_64': { signature: 'firma', url: 'https://github.com/descarga' } }
    })
  })

  it('un error de GitHub corta con el estado y la respuesta', async () => {
    const fetchFn = async () => ({ ok: false, status: 401, json: async () => ({}), text: async () => 'Bad credentials' })

    await expect(prepareRelease({ fetchFn, token: 't', tag: 'rust-v0.1.1', name: 'x', draft: true })).rejects.toThrow(
      'GitHub respondió 401 a GET /repos/edlazo/Colmena/releases?per_page=100&page=1: Bad credentials'
    )
  })
})
