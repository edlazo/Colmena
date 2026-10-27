import type { BrakeData, BrakeStore } from '../core/brake/brake'
import type { EncryptedFile } from './encrypted-file'

/**
 * Estado del freno en un archivo encriptado aparte de la base de datos: así sigue
 * activado aunque la app se cierre y no se borra al cerrar sesión.
 */
export class FileBrakeStore implements BrakeStore {
  private readonly file: EncryptedFile

  constructor(file: EncryptedFile) {
    this.file = file
  }

  async load(): Promise<BrakeData | null> {
    const text = await this.file.read()
    if (text === null) return null
    try {
      const data = JSON.parse(text) as Partial<BrakeData>
      if (typeof data.state?.status !== 'string' || !Array.isArray(data.logins)) return null
      return {
        state: data.state,
        day: String(data.day ?? ''),
        dayCount: Number(data.dayCount) || 0,
        firstDownloads: Number(data.firstDownloads) || 0,
        logins: data.logins.filter((at): at is string => typeof at === 'string'),
        errors: Number(data.errors) || 0
      }
    } catch {
      return null
    }
  }

  async save(data: BrakeData): Promise<void> {
    await this.file.write(JSON.stringify(data))
  }
}
