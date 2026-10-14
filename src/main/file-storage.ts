import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import type { BlobStorage } from '../core/db/database'

/** Archivo en disco para la base de datos encriptada. */
export class FileStorage implements BlobStorage {
  private readonly path: string

  constructor(path: string) {
    this.path = path
  }

  async read(): Promise<Uint8Array | null> {
    try {
      return await readFile(this.path)
    } catch (err) {
      if (isNotFound(err)) return null
      throw err
    }
  }

  async write(data: Uint8Array): Promise<void> {
    await mkdir(dirname(this.path), { recursive: true })
    // Se escribe aparte y se renombra para no dejar un archivo a medias si la app se cierra.
    const tmp = `${this.path}.tmp`
    await writeFile(tmp, data)
    await rename(tmp, this.path)
  }

  /**
   * Aparta el archivo sin borrarlo, para cuando no se puede leer.
   * Devuelve la nueva ubicación, o `null` si no había archivo.
   */
  async moveAside(now: Date = new Date()): Promise<string | null> {
    const target = `${this.path}.ilegible-${now.toISOString().replace(/[:.]/g, '-')}`
    try {
      await rename(this.path, target)
      return target
    } catch (err) {
      if (isNotFound(err)) return null
      throw err
    }
  }
}

function isNotFound(err: unknown): boolean {
  return typeof err === 'object' && err !== null && 'code' in err && err.code === 'ENOENT'
}
