import { mkdir, readdir, rename, rm, writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import type { MaterialFiles } from '../core/material/downloader'
import { isMielId } from './ipc'

const PARTIAL = '.part'

/** El material en `material/<comisión>/`, dentro de los datos de la app. Nada se escribe fuera de esa carpeta. */
export class DiskMaterialFiles implements MaterialFiles {
  private readonly root: string

  constructor(root: string) {
    this.root = root
  }

  async write(comisionId: string, name: string, bytes: Uint8Array): Promise<void> {
    const path = this.file(comisionId, name)
    await mkdir(this.dir(comisionId), { recursive: true })
    // Se escribe aparte y se renombra al final: un corte a la mitad no deja un archivo roto con su nombre.
    await writeFile(path + PARTIAL, bytes)
    await rename(path + PARTIAL, path)
  }

  async list(): Promise<Map<string, string[]>> {
    const result = new Map<string, string[]>()
    const dirs = await readdir(this.root, { withFileTypes: true }).catch(() => [])
    for (const dir of dirs) {
      if (!dir.isDirectory() || !isMielId(dir.name)) continue
      result.set(dir.name, await readdir(join(this.root, dir.name)))
    }
    return result
  }

  async remove(comisionId: string, name?: string): Promise<void> {
    await rm(name === undefined ? this.dir(comisionId) : this.file(comisionId, name), { recursive: true, force: true })
  }

  private dir(comisionId: string): string {
    if (!isMielId(comisionId)) throw new Error('Comisión inválida')
    return join(this.root, comisionId)
  }

  private file(comisionId: string, name: string): string {
    if (name !== basename(name) || name === '' || name.startsWith('.')) throw new Error('Nombre de archivo inválido')
    return join(this.dir(comisionId), name)
  }
}
