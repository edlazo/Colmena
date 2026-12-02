import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { googleForRust, realConfig, realInstaller } from '../scripts/instalador-real.mjs'

describe('el instalador del modo real', () => {
  it('se llama Colmena, prende el modo real y su ejecutable no se llama como el de Electron', () => {
    const config = realConfig()

    expect(config.productName).toBe('Colmena')
    expect(config.build.features).toEqual(['modo-real'])
    // Los instaladores de Electron cierran los procesos llamados "Colmena.exe", sin distinguir mayúsculas.
    expect(`${config.mainBinaryName}.exe`.toLowerCase()).not.toBe('colmena.exe')
    expect(realInstaller()).toMatch(/Colmena_\d+\.\d+\.\d+_x64-setup\.exe$/)
  })

  it('no comparte el identificador con la de modo espejo, ni el nombre del inicio con Windows', () => {
    const { identifier } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')) as { identifier: string }

    expect(realConfig().identifier).toBe('ar.colmena.escritorio')
    expect(realConfig().identifier).not.toBe(identifier)
    expect(readFileSync('src-tauri/instalador.nsh', 'utf8')).toContain('!define COLMENA_RUN_NAME "${BUNDLEID}"')
  })

  it('la configuración de todos los días no prende el modo real', () => {
    const conf = readFileSync('src-tauri/tauri.conf.json', 'utf8')
    const pkg = JSON.parse(readFileSync('package.json', 'utf8')) as { scripts: Record<string, string> }

    expect(conf).not.toContain('modo-real')
    expect(pkg.scripts['instalador:rust']).toBe('tauri build')
    expect(pkg.scripts['dev:rust']).not.toContain('real')
  })

  it('solo al publicar se firma', () => {
    expect(realConfig().bundle.createUpdaterArtifacts).toBeUndefined()
    expect(realConfig({ sign: true }).bundle.createUpdaterArtifacts).toBe(true)
  })

  it('lleva las licencias de terceros, se firme o no', () => {
    const resources = { '../build/licencias/rust.txt': 'LICENCIAS-DE-TERCEROS.txt' }

    expect(realConfig().bundle.resources).toEqual(resources)
    expect(realConfig({ sign: true }).bundle.resources).toEqual(resources)
  })

  it('sin el cliente de Google no se arma', () => {
    expect(() => googleForRust({ MAIN_VITE_GOOGLE_CLIENT_ID: 'id' })).toThrow('MAIN_VITE_GOOGLE_CLIENT_SECRET')
    expect(googleForRust({ MAIN_VITE_GOOGLE_CLIENT_ID: 'id', MAIN_VITE_GOOGLE_CLIENT_SECRET: 's' })).toEqual({ COLMENA_GOOGLE_ID: 'id', COLMENA_GOOGLE_SECRET: 's' })
  })
})
