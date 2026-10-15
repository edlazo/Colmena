import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { copyOldUserData } from '../src/main/old-user-data'

let appData: string

const folder = (name: string, files: Record<string, string>) => {
  mkdirSync(join(appData, name), { recursive: true })
  for (const [file, text] of Object.entries(files)) writeFileSync(join(appData, name, file), text)
}

beforeEach(() => {
  appData = mkdtempSync(join(tmpdir(), 'appdata-'))
})

afterEach(() => {
  rmSync(appData, { recursive: true, force: true })
})

describe('datos de Notificador Universitario', () => {
  it('la primera vez copia la carpeta entera, con Local State', () => {
    folder('Notificador Universitario', { 'datos.db': 'base', 'credenciales.bin': 'cuenta', 'Local State': 'clave' })

    expect(copyOldUserData(join(appData, 'Colmena'))).toBe(true)

    expect(readFileSync(join(appData, 'Colmena', 'Local State'), 'utf8')).toBe('clave')
    expect(readFileSync(join(appData, 'Colmena', 'datos.db'), 'utf8')).toBe('base')
    expect(existsSync(join(appData, 'Notificador Universitario', 'datos.db'))).toBe(true)
    expect(existsSync(join(appData, 'Colmena.copiando'))).toBe(false)
  })

  it('también la de pruebas', () => {
    folder('Notificador Universitario (pruebas)', { 'datos.db': 'base de pruebas' })

    expect(copyOldUserData(join(appData, 'Colmena (pruebas)'))).toBe(true)
    expect(readFileSync(join(appData, 'Colmena (pruebas)', 'datos.db'), 'utf8')).toBe('base de pruebas')
  })

  it('si Colmena ya tiene su carpeta, o no hay nada viejo, no toca nada', () => {
    folder('Notificador Universitario', { 'datos.db': 'vieja' })
    folder('Colmena', { 'datos.db': 'nueva' })

    expect(copyOldUserData(join(appData, 'Colmena'))).toBe(false)
    expect(readFileSync(join(appData, 'Colmena', 'datos.db'), 'utf8')).toBe('nueva')
    expect(copyOldUserData(join(appData, 'Otra'))).toBe(false)
  })
})
