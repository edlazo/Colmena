import { safeStorage } from 'electron'
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'

/**
 * Archivo encriptado con la protección de datos de Windows (DPAPI).
 * Solo lo puede abrir el mismo usuario de Windows que lo escribió.
 */
export class EncryptedFile {
  private readonly path: string

  constructor(path: string) {
    this.path = path
  }

  /** Devuelve `null` si el archivo no existe o no se puede desencriptar. */
  async read(): Promise<string | null> {
    try {
      return safeStorage.decryptString(await readFile(this.path))
    } catch {
      return null
    }
  }

  async write(text: string): Promise<void> {
    if (!safeStorage.isEncryptionAvailable()) {
      throw new Error('La encriptación de Windows no está disponible; no se guarda nada sin encriptar')
    }
    await mkdir(dirname(this.path), { recursive: true })
    // Se escribe aparte y se renombra para no dejar un archivo a medias si la app se cierra.
    const tmp = `${this.path}.tmp`
    await writeFile(tmp, safeStorage.encryptString(text))
    await rename(tmp, this.path)
  }

  async remove(): Promise<void> {
    await rm(this.path, { force: true })
  }
}
