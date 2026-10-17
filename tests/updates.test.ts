import { EventEmitter } from 'node:events'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { CHECK_EVERY_MS, RETRY_MS, UpdateService, type Updater } from '../src/main/updates'

/** electron-updater de mentira: emite los mismos eventos y anota lo que se le pidió. */
class FakeUpdater extends EventEmitter implements Updater {
  autoDownload = false
  autoInstallOnAppQuit = false
  checks = 0
  installs: [boolean | undefined, boolean | undefined][] = []
  /** Lo que pasa al buscar: por defecto, no hay nada nuevo. */
  onCheck: () => void = () => this.emit('update-not-available')

  async checkForUpdates(): Promise<unknown> {
    this.checks++
    this.onCheck()
    return null
  }

  quitAndInstall(isSilent?: boolean, isForceRunAfter?: boolean): void {
    this.installs.push([isSilent, isForceRunAfter])
  }
}

const NOW = new Date('2026-10-15T15:00:00.000Z')

let updater: FakeUpdater
let ready: string[]
let service: UpdateService

beforeEach(() => {
  vi.useFakeTimers()
  updater = new FakeUpdater()
  ready = []
  service = new UpdateService({ updater, current: '0.2.0', onReady: (v) => ready.push(v), now: () => NOW })
})

afterEach(() => {
  vi.useRealTimers()
})

describe('actualizaciones', () => {
  it('busca al abrir la app y una vez por día, y baja e instala sola al salir', async () => {
    service.start()
    await vi.advanceTimersByTimeAsync(0)
    expect(updater.checks).toBe(1)
    expect(updater.autoDownload).toBe(true)
    expect(updater.autoInstallOnAppQuit).toBe(true)
    expect(service.getState()).toEqual({ status: 'idle', current: '0.2.0', checkedAt: NOW.toISOString() })

    await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS)
    expect(updater.checks).toBe(2)
  })

  it('una versión nueva se baja en segundo plano y, lista, avisa', async () => {
    updater.onCheck = () => updater.emit('update-available', { version: '0.3.0' })
    const states: string[] = []
    service.onChange((s) => states.push(s.status))
    service.start()
    await vi.advanceTimersByTimeAsync(0)

    updater.emit('download-progress', { percent: 41.6 })
    expect(service.getState()).toEqual({ status: 'downloading', current: '0.2.0', latest: '0.3.0', percent: 42 })

    updater.emit('update-downloaded', { version: '0.3.0' })
    expect(service.getState()).toEqual({ status: 'ready', current: '0.2.0', latest: '0.3.0' })
    expect(ready).toEqual(['0.3.0'])
    expect(states).toEqual(['checking', 'downloading', 'downloading', 'ready'])
  })

  it('"Actualizar" instala sin preguntar y vuelve a abrir la app; sin una lista, no hace nada', async () => {
    service.start()
    await vi.advanceTimersByTimeAsync(0)
    expect(service.install()).toBe(false)

    updater.emit('update-downloaded', { version: '0.3.0' })
    expect(service.install()).toBe(true)
    expect(updater.installs).toEqual([[true, true]])
  })

  it('durante una entrega no instala: cerrar la app la cortaría', async () => {
    let delivering = true
    const guarded = new UpdateService({ updater, current: '0.2.0', now: () => NOW, delivering: () => delivering })
    guarded.start()
    await vi.advanceTimersByTimeAsync(0)
    updater.emit('update-downloaded', { version: '0.3.0' })

    expect(guarded.install()).toBe(false)
    expect(updater.installs).toEqual([])

    delivering = false
    expect(guarded.install()).toBe(true)
  })

  it('"Buscar actualizaciones" no vuelve a buscar mientras baja una o si ya hay una lista', async () => {
    service.start()
    await vi.advanceTimersByTimeAsync(0)
    updater.emit('update-available', { version: '0.3.0' })

    await service.check()
    updater.emit('update-downloaded', { version: '0.3.0' })
    await service.check()

    expect(updater.checks).toBe(1)
  })

  it('si falla la búsqueda, lo dice; un error después no borra una versión que ya estaba lista', async () => {
    updater.onCheck = () => {
      throw new Error('Sin conexión')
    }
    service.start()
    await vi.advanceTimersByTimeAsync(0)
    expect(service.getState()).toEqual({ status: 'error', current: '0.2.0', checkedAt: NOW.toISOString(), error: 'Sin conexión' })

    updater.emit('update-downloaded', { version: '0.3.0' })
    updater.emit('error', new Error('otra cosa'))
    expect(service.getState().status).toBe('ready')
  })

  it('si la búsqueda falla, vuelve a intentar al rato y no recién al otro día', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    updater.onCheck = () => {
      throw new Error('getaddrinfo ENOTFOUND github.com')
    }
    service.start()
    await vi.advanceTimersByTimeAsync(0)

    updater.onCheck = () => updater.emit('update-not-available')
    await vi.advanceTimersByTimeAsync(RETRY_MS)

    expect(updater.checks).toBe(2)
    expect(service.getState().status).toBe('idle')
  })

  it('en desarrollo no busca nada', async () => {
    const dev = new UpdateService({ updater: null, current: '0.2.0' })
    dev.start()

    expect(await dev.check()).toEqual({ status: 'disabled', current: '0.2.0' })
    expect(dev.install()).toBe(false)
  })
})
