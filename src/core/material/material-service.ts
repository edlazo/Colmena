import type {
  BusquedaDeMaterial,
  CarpetaDeMaterial,
  ElementoDeMaterial,
  EstadoDeArchivo,
  FormatoDeMaterial,
  MaterialDeMateria,
  ProgresoDeMaterial,
  ResultadoDeMaterial
} from '../../shared/material'
import type { AppDatabase } from '../db/database'

type Listener = () => void

type MaterialRow = {
  comision_id: string
  materia: string
  id: string
  carpeta: string
  carpeta_descripcion: string | null
  seccion: string
  seccion_descripcion: string | null
  tipo: 'archivo' | 'link' | 'video'
  nombre: string
  descripcion: string | null
  lectura: string
  subida: string
  bytes: number | null
  archivo: string | null
  /** La versión que está en la PC y la que muestra MIeL ("subida|bytes"). */
  bajado_de: string | null
  version: string
  intentos: number
  fallo: string | null
}

/** El archivo que se está bajando en este momento, si hay uno. */
type Downloading = () => { comisionId: string; id: string } | null

/** La pestaña y la sección Material. Avisa cuando cambian los datos, para que la interfaz los vuelva a pedir. */
export class MaterialService {
  private readonly db: AppDatabase
  private readonly downloading: Downloading
  private readonly listeners = new Set<Listener>()

  constructor(db: AppDatabase, downloading: Downloading = () => null) {
    this.db = db
    this.downloading = downloading
  }

  /** `null` si la comisión ya no está en MIeL. */
  get(comisionId: string): MaterialDeMateria | null {
    const comision = this.db.get<{ material_leido_el: string | null }>('SELECT material_leido_el FROM comisiones WHERE id = ?', [
      comisionId
    ])
    if (!comision) return null

    // Los renglones vienen en el orden de la página: una carpeta o sección nueva empieza donde cambia el nombre.
    const carpetas: CarpetaDeMaterial[] = []
    for (const row of this.rows('m.comision_id = ?', [comisionId])) {
      let carpeta = carpetas.at(-1)
      if (carpeta?.nombre !== row.carpeta) {
        carpeta = { nombre: row.carpeta, descripcion: row.carpeta_descripcion, secciones: [] }
        carpetas.push(carpeta)
      }
      let seccion = carpeta.secciones.at(-1)
      if (seccion?.nombre !== row.seccion) {
        seccion = { nombre: row.seccion, descripcion: row.seccion_descripcion, elementos: [] }
        carpeta.secciones.push(seccion)
      }
      seccion.elementos.push(this.element(row))
    }
    return { comisionId, leidoEl: comision.material_leido_el, carpetas }
  }

  /** Busca en el material de las materias que se siguen, en el orden de las materias y de MIeL. */
  search(busqueda: BusquedaDeMaterial): ResultadoDeMaterial[] {
    const words = plain(busqueda.texto).split(/\s+/).filter(Boolean)
    return this.rows('c.seguida = 1', [])
      .map((row) => ({ row, e: this.element(row) }))
      .filter(({ row, e }) => {
        const haystack = plain([row.nombre, row.descripcion ?? '', row.carpeta, row.seccion].join(' '))
        return (
          words.every((word) => haystack.includes(word)) &&
          (busqueda.formatos === undefined || busqueda.formatos.includes(e.formato)) &&
          (busqueda.obligatoria === undefined || isObligatoria(row.lectura) === busqueda.obligatoria) &&
          (busqueda.desde === undefined || row.subida >= busqueda.desde) &&
          (busqueda.hasta === undefined || row.subida <= busqueda.hasta) &&
          (busqueda.sinVer === undefined || e.sinVer === busqueda.sinVer)
        )
      })
      .map(({ row, e }) => ({ ...e, comisionId: row.comision_id, materia: row.materia, carpeta: row.carpeta, seccion: row.seccion }))
  }

  /** Cuánto falta bajar de las materias que se siguen y cuánto ocupa. */
  progress(): ProgresoDeMaterial {
    const progreso: ProgresoDeMaterial = { bajados: 0, total: 0, porMateria: [], faltan: [] }
    for (const row of this.rows("c.seguida = 1 AND m.tipo = 'archivo'", [])) {
      const e = this.element(row)
      let materia = progreso.porMateria.at(-1)
      if (materia?.comisionId !== row.comision_id) {
        materia = { comisionId: row.comision_id, materia: row.materia, bajados: 0, total: 0, bytesEnLaPc: 0 }
        progreso.porMateria.push(materia)
      }
      materia.total++
      progreso.total++
      if (e.estado === 'bajado') {
        materia.bajados++
        progreso.bajados++
        materia.bytesEnLaPc += e.bytes ?? 0
      } else if (e.estado !== null) {
        progreso.faltan.push({ comisionId: row.comision_id, materia: row.materia, id: row.id, nombre: row.nombre, estado: e.estado })
      }
    }
    return progreso
  }

  onChange(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Se llama cuando cambian los datos por afuera, por ejemplo al terminar una vuelta. */
  changed(): void {
    for (const listener of this.listeners) listener()
  }

  private rows(where: string, params: string[]): MaterialRow[] {
    return this.db.all<MaterialRow>(
      `SELECT m.comision_id, c.nombre AS materia, m.id, m.carpeta, m.carpeta_descripcion, m.seccion, m.seccion_descripcion,
         m.tipo, m.nombre, m.descripcion, m.lectura, m.subida, m.bytes, m.archivo, m.bajado_de,
         m.subida || '|' || COALESCE(m.bytes, '') AS version, m.intentos, m.fallo
       FROM material m JOIN comisiones c ON c.id = m.comision_id
       WHERE ${where}
       ORDER BY c.orden, m.orden`,
      params
    )
  }

  private element(row: MaterialRow): ElementoDeMaterial {
    const current = this.downloading()
    let estado: EstadoDeArchivo | null = null
    if (row.tipo === 'archivo') {
      if (current?.comisionId === row.comision_id && current.id === row.id) estado = 'bajando'
      else if (row.bajado_de === row.version) estado = 'bajado'
      else if (row.intentos > 0) estado = 'no-se-pudo'
      else estado = 'por-bajar'
    }
    return {
      id: row.id,
      formato: formatOf(row.tipo, row.archivo),
      nombre: row.nombre,
      descripcion: row.descripcion,
      lectura: row.lectura,
      subida: row.subida,
      bytes: row.bytes,
      estado,
      motivo: estado === 'no-se-pudo' ? row.fallo : null,
      // Hasta que se pueda abrir desde Colmena, todo queda sin ver.
      sinVer: true
    }
  }
}

const EXTENSIONS: Record<string, FormatoDeMaterial> = {
  pdf: 'pdf',
  png: 'imagen',
  jpg: 'imagen',
  jpeg: 'imagen',
  gif: 'imagen',
  webp: 'imagen',
  bmp: 'imagen',
  doc: 'documento',
  docx: 'documento',
  odt: 'documento',
  rtf: 'documento',
  txt: 'documento',
  ppt: 'presentacion',
  pptx: 'presentacion',
  pps: 'presentacion',
  ppsx: 'presentacion',
  odp: 'presentacion',
  xls: 'planilla',
  xlsx: 'planilla',
  ods: 'planilla',
  csv: 'planilla',
  zip: 'comprimido',
  rar: 'comprimido',
  '7z': 'comprimido'
}

/** El formato sale de la extensión. Un SVG queda como `otro`: puede traer código y no va al visor. */
export function formatOf(tipo: MaterialRow['tipo'], archivo: string | null): FormatoDeMaterial {
  if (tipo !== 'archivo') return tipo
  const extension = /\.([a-z0-9]+)$/i.exec(archivo ?? '')?.[1]?.toLowerCase() ?? ''
  return EXTENSIONS[extension] ?? 'otro'
}

function isObligatoria(lectura: string): boolean {
  return plain(lectura) === 'obligatoria'
}

/** Sin acentos ni mayúsculas, para buscar. */
function plain(value: string): string {
  return value
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
}
