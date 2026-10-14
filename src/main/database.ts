import { randomBytes } from 'node:crypto'
import { KEY_BYTES, UnreadableDataError } from '../core/db/cipher'
import { AppDatabase } from '../core/db/database'
import type { FileStorage } from './file-storage'

/** Guarda un texto protegido por Windows. Lo cumple `EncryptedFile`. */
export interface SecretFile {
  read(): Promise<string | null>
  write(text: string): Promise<void>
}

export interface DatabaseFiles {
  storage: FileStorage
  /** Clave de la base de datos, protegida por Windows. */
  keyFile: SecretFile
}

/**
 * Abre la base de datos de la app. Si la clave o el archivo no se pueden leer,
 * aparta el archivo viejo sin borrarlo y empieza con una base vacía.
 */
export async function openAppDatabase({ storage, keyFile }: DatabaseFiles): Promise<AppDatabase> {
  let key = decodeKey(await keyFile.read())
  if (key === null) {
    // Sin su clave, una base guardada no se puede abrir.
    await storage.moveAside()
    key = randomBytes(KEY_BYTES)
    await keyFile.write(key.toString('base64'))
  }

  try {
    return await AppDatabase.open({ storage, key })
  } catch (err) {
    if (!(err instanceof UnreadableDataError)) throw err
    await storage.moveAside()
    return AppDatabase.open({ storage, key })
  }
}

function decodeKey(text: string | null): Buffer | null {
  if (text === null) return null
  const key = Buffer.from(text, 'base64')
  return key.length === KEY_BYTES ? key : null
}
