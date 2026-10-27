import type { AperturaDeMaterial, FormatoDeMaterial } from '../../shared/material'
import type { AppDatabase } from '../db/database'
import type { MaterialFiles } from './downloader'
import { fileName } from './names'
import { formatOf } from './material-service'

/** Protocolo con el que el visor pide un PDF o una imagen: `colmena-material://archivo/<comisión>/<número>`. */
export const MATERIAL_SCHEME = 'colmena-material'

/** Lo que el sistema hace por la app. Lo cumple `shell` de Electron. */
export interface Desktop {
  /** Abre un archivo o una carpeta con su programa de Windows. Devuelve el error, o `''` si salió bien. */
  openPath(path: string): Promise<string>
  openExternal(url: string): Promise<void>
  showItemInFolder(path: string): void
}

export interface MaterialOpenerOptions {
  db: AppDatabase
  files: MaterialFiles
  desktop: Desktop
  /** Baja un archivo en el momento, como pedido del usuario. */
  downloadNow: (comisionId: string, id: string) => Promise<void>
  /** Le avisa a MIeL que se abrió un link o un video, como hace su página. */
  markOpened: (comisionId: string, id: string) => Promise<void>
  /** Se llama cuando un elemento deja de estar sin ver. */
  onChange?: () => void
  now?: () => Date
}

type Row = { tipo: 'archivo' | 'link' | 'video'; url: string; archivo: string | null; version: string; bajado_de: string | null; fallo: string | null }

/** Se ven en el visor de Colmena. */
const VIEWER: ReadonlySet<FormatoDeMaterial> = new Set(['pdf', 'imagen'])

/**
 * Se abren con su programa de Windows. Lo demás solo se muestra en su carpeta: un programa
 * (`.exe`, `.bat`, `.js`) se ejecutaría con un clic, y no todos respetan la marca de venido de internet.
 */
const OPEN_WITH_WINDOWS: ReadonlySet<FormatoDeMaterial> = new Set(['pdf', 'imagen', 'documento', 'presentacion', 'planilla', 'comprimido'])

/** Abre el material: en el visor, con su programa de Windows o en el navegador. Nunca abre nada fuera de la carpeta `material`. */
export class MaterialOpener {
  private readonly db: AppDatabase
  private readonly files: MaterialFiles
  private readonly desktop: Desktop
  private readonly downloadNow: (comisionId: string, id: string) => Promise<void>
  private readonly markOpened: (comisionId: string, id: string) => Promise<void>
  private readonly onChange: () => void
  private readonly now: () => Date

  constructor(options: MaterialOpenerOptions) {
    this.db = options.db
    this.files = options.files
    this.desktop = options.desktop
    this.downloadNow = options.downloadNow
    this.markOpened = options.markOpened
    this.onChange = options.onChange ?? (() => {})
    this.now = options.now ?? (() => new Date())
  }

  /** Si es un archivo sin bajar, lo baja antes. Abrirlo lo saca de "sin ver". */
  async open(comisionId: string, id: string): Promise<AperturaDeMaterial> {
    let row = this.row(comisionId, id)
    if (!row) return { en: 'error', motivo: 'Ese material ya no está en MIeL.' }

    if (row.tipo !== 'archivo') {
      if (!isWebUrl(row.url)) return { en: 'error', motivo: 'La dirección no es una página web.' }
      await this.desktop.openExternal(row.url)
      await this.seen(comisionId, id)
      // No se espera: si MIeL no responde, el link ya está abierto igual.
      this.markOpened(comisionId, id).catch((err: unknown) => console.error('No se pudo avisar a MIeL que se abrió el material', err))
      return { en: 'afuera' }
    }

    if (row.bajado_de !== row.version) {
      try {
        await this.downloadNow(comisionId, id)
      } catch (err) {
        return { en: 'error', motivo: err instanceof Error ? err.message : String(err) }
      }
      row = this.row(comisionId, id)
      if (!row || row.bajado_de !== row.version) return { en: 'error', motivo: row?.fallo ?? 'No se pudo bajar el archivo.' }
    }

    await this.seen(comisionId, id)
    const formato = formatOf('archivo', row.archivo)
    if (VIEWER.has(formato)) return { en: 'visor', url: `${MATERIAL_SCHEME}://archivo/${comisionId}/${id}` }
    const path = this.files.path(comisionId, fileName(id, row.archivo))
    if (!OPEN_WITH_WINDOWS.has(formato)) {
      this.desktop.showItemInFolder(path)
      return { en: 'afuera' }
    }
    const failed = await this.desktop.openPath(path)
    return failed ? { en: 'error', motivo: failed } : { en: 'afuera' }
  }

  /** "Abrir con Windows", desde el visor. */
  async openOutside(comisionId: string, id: string): Promise<void> {
    const { path, formato } = this.downloaded(comisionId, id)
    if (!OPEN_WITH_WINDOWS.has(formato)) return this.desktop.showItemInFolder(path)
    const failed = await this.desktop.openPath(path)
    if (failed) throw new Error(failed)
  }

  /** "Mostrar en la carpeta". */
  showInFolder(comisionId: string, id: string): void {
    this.desktop.showItemInFolder(this.downloaded(comisionId, id).path)
  }

  /** "Mostrar la carpeta" de una materia. */
  async showFolder(comisionId: string): Promise<void> {
    const failed = await this.desktop.openPath(this.files.path(comisionId))
    if (failed) throw new Error('Todavía no se bajó nada de esta materia.')
  }

  /** Para el protocolo del visor: dónde está un PDF o una imagen ya bajados. `null` para cualquier otra cosa. */
  viewerPath(comisionId: string, id: string): string | null {
    const row = this.row(comisionId, id)
    if (!row || row.tipo !== 'archivo' || row.bajado_de !== row.version || !VIEWER.has(formatOf('archivo', row.archivo))) return null
    return this.files.path(comisionId, fileName(id, row.archivo))
  }

  private downloaded(comisionId: string, id: string): { path: string; formato: FormatoDeMaterial } {
    const row = this.row(comisionId, id)
    if (!row || row.tipo !== 'archivo' || row.bajado_de !== row.version) throw new Error('Ese archivo todavía no se bajó.')
    return { path: this.files.path(comisionId, fileName(id, row.archivo)), formato: formatOf('archivo', row.archivo) }
  }

  private row(comisionId: string, id: string): Row | null {
    return (
      this.db.get<Row>(
        `SELECT tipo, url, archivo, subida || '|' || COALESCE(bytes, '') AS version, bajado_de, fallo
         FROM material WHERE comision_id = ? AND id = ?`,
        [comisionId, id]
      ) ?? null
    )
  }

  private async seen(comisionId: string, id: string): Promise<void> {
    const at = this.now().toISOString()
    await this.db.write((db) =>
      db.run('UPDATE material SET abierto_el = COALESCE(abierto_el, ?) WHERE comision_id = ? AND id = ?', [at, comisionId, id])
    )
    this.onChange()
  }
}

function isWebUrl(value: string): boolean {
  try {
    const { protocol } = new URL(value)
    return protocol === 'http:' || protocol === 'https:'
  } catch {
    return false
  }
}
