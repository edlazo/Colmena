/**
 * Lo que muestran la pestaña Material de cada materia y la sección Material de la barra lateral.
 * Las fechas van como `aaaa-mm-dd`. Cada elemento se identifica por su comisión y su número.
 */

/** Los links y los videos no se bajan: se abren en el navegador. */
export type FormatoDeMaterial = 'pdf' | 'imagen' | 'documento' | 'presentacion' | 'planilla' | 'comprimido' | 'otro' | 'link' | 'video'

export const FORMATOS_DE_MATERIAL: readonly FormatoDeMaterial[] = [
  'pdf',
  'imagen',
  'documento',
  'presentacion',
  'planilla',
  'comprimido',
  'otro',
  'link',
  'video'
]

export type EstadoDeArchivo = 'por-bajar' | 'bajando' | 'bajado' | 'no-se-pudo'

export interface ElementoDeMaterial {
  /** Número en MIeL. */
  id: string
  formato: FormatoDeMaterial
  nombre: string
  descripcion: string | null
  /** `Obligatoria`, `Complementaria` o lo que muestre MIeL. */
  lectura: string
  subida: string
  /** Aproximado: MIeL lo redondea a KB. `null` en links y videos. */
  bytes: number | null
  /** `null` en links y videos. */
  estado: EstadoDeArchivo | null
  /** Por qué no se pudo bajar. Si fue el freno, dice hasta cuándo. */
  motivo: string | null
  /** Hasta que se abre en Colmena. */
  sinVer: boolean
}

export interface SeccionDeMaterial {
  nombre: string
  descripcion: string | null
  elementos: ElementoDeMaterial[]
}

export interface CarpetaDeMaterial {
  nombre: string
  descripcion: string | null
  secciones: SeccionDeMaterial[]
}

/** El material de una materia, en el orden de MIeL. */
export interface MaterialDeMateria {
  comisionId: string
  /** Última vez que se leyó la lista; `null` = todavía no se leyó. */
  leidoEl: string | null
  carpetas: CarpetaDeMaterial[]
}

/** Filtros de la sección Material. Un campo que no está no filtra. */
export interface BusquedaDeMaterial {
  /** Se busca en el nombre, la descripción, la carpeta y la sección, sin distinguir acentos ni mayúsculas. */
  texto: string
  formatos?: FormatoDeMaterial[]
  /** `true`: solo la de lectura obligatoria; `false`: solo la otra. */
  obligatoria?: boolean
  /** Fecha de subida, desde y hasta ese día inclusive. */
  desde?: string
  hasta?: string
  sinVer?: boolean
}

export interface ResultadoDeMaterial extends ElementoDeMaterial {
  comisionId: string
  materia: string
  carpeta: string
  seccion: string
}

/** Un archivo que falta bajar, para "Ver cuáles". */
export interface ArchivoPorBajar {
  comisionId: string
  materia: string
  id: string
  nombre: string
  estado: 'por-bajar' | 'bajando' | 'no-se-pudo'
}

/** Progreso de la bajada y espacio que ocupa, de las materias que se siguen. */
export interface ProgresoDeMaterial {
  bajados: number
  total: number
  porMateria: { comisionId: string; materia: string; bajados: number; total: number; bytesEnLaPc: number }[]
  faltan: ArchivoPorBajar[]
}

/**
 * Cómo se abrió un elemento. `visor`: un PDF o una imagen, que la ventana muestra con esa dirección.
 * `afuera`: se abrió con su programa de Windows o en el navegador.
 */
export type AperturaDeMaterial = { en: 'visor'; url: string } | { en: 'afuera' } | { en: 'error'; motivo: string }
