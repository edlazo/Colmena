import { mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { openAppDatabase, type SecretFile } from '../src/main/database'
import { FileStorage } from '../src/main/file-storage'

/** Ocupa el lugar del archivo protegido por Windows. */
class MemorySecret implements SecretFile {
  text: string | null = null

  async read(): Promise<string | null> {
    return this.text
  }

  async write(text: string): Promise<void> {
    this.text = text
  }
}

let dir: string
let path: string
let keyFile: MemorySecret

const open = () => openAppDatabase({ storage: new FileStorage(path), keyFile })
const asideFiles = async () => (await readdir(dir)).filter((name) => name.includes('.ilegible-'))

beforeEach(async () => {
  dir = await mkdtemp(join(tmpdir(), 'notificador-'))
  path = join(dir, 'datos.db')
  keyFile = new MemorySecret()
})

afterEach(async () => {
  await rm(dir, { recursive: true, force: true })
})

describe('openAppDatabase', () => {
  it('la primera vez crea la clave y el archivo encriptado', async () => {
    const db = await open()
    await db.close()

    expect(Buffer.from(keyFile.text!, 'base64')).toHaveLength(32)
    expect((await readFile(path)).subarray(0, 4).toString()).toBe('NUDB')
    expect(await readdir(dir)).toEqual(['datos.db'])
  })

  it('al reabrir usa la misma clave y recupera los datos', async () => {
    const first = await open()
    await first.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['nota', 'sigue acá']))
    await first.close()
    const key = keyFile.text

    const second = await open()

    expect(keyFile.text).toBe(key)
    expect(second.setting('nota')).toBe('sigue acá')
    await second.close()
  })

  it('si se perdió la clave, aparta la base vieja sin borrarla y empieza una nueva', async () => {
    const first = await open()
    await first.write((tx) => tx.run('INSERT INTO ajustes VALUES (?, ?)', ['nota', 'vieja']))
    await first.close()
    const old = await readFile(path)
    keyFile.text = null

    const second = await open()

    expect(second.setting('nota')).toBeNull()
    const aside = await asideFiles()
    expect(aside).toHaveLength(1)
    expect((await readFile(join(dir, aside[0]!))).equals(old)).toBe(true)
    await second.close()
  })

  it('si el archivo está dañado, lo aparta y empieza una base nueva', async () => {
    const first = await open()
    await first.close()
    await writeFile(path, 'esto no es la base de datos')

    const second = await open()

    expect(second.setting('instalada_el')).not.toBeNull()
    expect(await asideFiles()).toHaveLength(1)
    await second.close()
  })
})
