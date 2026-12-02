import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
// @ts-expect-error: script de Node sin tipos.
import { builderCommand } from '../scripts/publicar.mjs'
// @ts-expect-error: script de Node sin tipos.
import { relevoConfig, relevoData } from '../scripts/relevo.mjs'
import { OLD_SHORTCUT } from '../src/main/relevo'

const { build } = JSON.parse(readFileSync('package.json', 'utf8')) as { build: Record<string, unknown> & { nsis: Record<string, unknown> } }

describe('la versión del relevo', () => {
  it('suma el instalador de Rust y cambia el nombre del acceso directo, y nada más', () => {
    const config = relevoConfig(build)

    expect(config.extraResources).toEqual([{ from: 'build/relevo', to: 'relevo' }])
    expect(`${config.nsis.shortcutName}.lnk`).toBe(OLD_SHORTCUT)
    expect({ ...config, extraResources: undefined, nsis: { ...config.nsis, shortcutName: build.nsis['shortcutName'] } }).toEqual({ ...build, extraResources: undefined })
  })

  it('le dice a la puerta dónde queda la de Rust y cómo se identifica', () => {
    expect(relevoData()).toEqual({ product: 'Colmena', exe: 'colmena-rust.exe', id: 'ar.colmena.escritorio' })
  })

  it('no empaqueta la interfaz de la de Rust, que queda en out/ al armarla', () => {
    expect(build['files']).toContain('!out/tauri/**')
  })

  it('una versión común no lleva el relevo', () => {
    expect(JSON.stringify(build)).not.toContain('relevo')
    expect(build.nsis['shortcutName']).toBe('Colmena')
  })

  it('se publica solo si se pide', () => {
    expect(builderCommand(false)).toBe('npx electron-builder --win --publish always')
    expect(builderCommand(true)).toBe('npx electron-builder --win --publish always --config scripts/relevo.config.cjs')
  })
})
