import type { CredentialStore, Credentials } from '../core/auth/credential-store'
import type { EncryptedFile } from './encrypted-file'

export class FileCredentialStore implements CredentialStore {
  private readonly file: EncryptedFile

  constructor(file: EncryptedFile) {
    this.file = file
  }

  async load(): Promise<Credentials | null> {
    const text = await this.file.read()
    if (text === null) return null
    try {
      const data: unknown = JSON.parse(text)
      // Las guardadas antes de poder elegir el sitio son del MIeL de la carrera.
      if (isCredentials(data)) return { usuario: data.usuario, clave: data.clave, sitio: 'sitio' in data && data.sitio === 'ingreso' ? 'ingreso' : 'miel' }
    } catch {
      // Un archivo ilegible equivale a no tener credenciales.
    }
    return null
  }

  async save(credentials: Credentials): Promise<void> {
    await this.file.write(JSON.stringify(credentials))
  }

  async clear(): Promise<void> {
    await this.file.remove()
  }
}

function isCredentials(data: unknown): data is Omit<Credentials, 'sitio'> {
  return (
    typeof data === 'object' &&
    data !== null &&
    'usuario' in data &&
    'clave' in data &&
    typeof data.usuario === 'string' &&
    typeof data.clave === 'string'
  )
}
