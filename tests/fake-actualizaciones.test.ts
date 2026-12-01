import type { Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { createFakeUpdates, nextVersion } from '../scripts/fake-actualizaciones.mjs'

let server: Server
let base: string
const installer = Buffer.from('instalador de prueba')

beforeEach(async () => {
  server = createFakeUpdates({ version: '0.1.1', installer, signature: 'firma' }) as Server
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
})

afterEach(() => {
  server.close()
})

describe('servidor de versiones falso', () => {
  it('anuncia la versión como el latest.json de tauri build, con el instalador en el mismo servidor', async () => {
    const manifest = (await (await fetch(`${base}/latest.json`)).json()) as {
      version: string
      platforms: Record<string, { signature: string; url: string }>
    }

    const windows = manifest.platforms['windows-x86_64']
    expect(manifest.version).toBe('0.1.1')
    expect(windows).toEqual({ signature: 'firma', url: `${base}/instalador.exe` })
    const bajado = Buffer.from(await (await fetch(windows?.url ?? '')).arrayBuffer())
    expect(bajado.equals(installer)).toBe(true)
  })

  it('caído, latest.json responde 503 hasta que se lo vuelve a prender', async () => {
    await fetch(`${base}/__pruebas/caido`, { method: 'POST' })
    expect((await fetch(`${base}/latest.json`)).status).toBe(503)

    await fetch(`${base}/__pruebas/caido`, { method: 'POST' })
    expect((await fetch(`${base}/latest.json`)).status).toBe(200)
  })

  it('la versión que anuncia por defecto es la siguiente a la de la app', () => {
    expect(nextVersion('0.1.0')).toBe('0.1.1')
    expect(nextVersion('1.9.9')).toBe('1.9.10')
  })
})
