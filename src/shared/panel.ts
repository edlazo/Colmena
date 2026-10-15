/**
 * Lo que muestra el panel principal. Las fechas de MIeL y de los recordatorios van como
 * `aaaa-mm-ddThh:mm` en hora local; los momentos en que la app vio algo, como texto ISO.
 * Los enlaces son rutas de MIeL (`/mensajeria/...`): la interfaz los abre con `miel.open`.
 */

export type ReminderStatus = 'por_verificar' | 'confirmado' | 'entregado' | 'descartado' | 'vencido'

/** Una entrega con fecha: un recordatorio confirmado, por verificar o ya entregado. */
export interface UpcomingDelivery {
  /** Número del recordatorio. */
  id: number
  titulo: string
  materia: string | null
  /** `aaaa-mm-ddThh:mm`, hora local. */
  vence: string
  estado: ReminderStatus
  /** Formato que escribió el usuario, por ejemplo "PDF". */
  formato: string | null
  /** Fecha de la entrega en MIeL, si la práctica enlazada ya tiene una. */
  entregadaEl: string | null
  /** Práctica en MIeL, o la primera fuente si no hay práctica enlazada. */
  enlace: string | null
}

/** De dónde salió un recordatorio detectado. */
export interface ReminderSource {
  tipo: 'mensaje' | 'foro' | 'practica' | 'evento' | 'correccion'
  /** La frase original, con la fecha. */
  frase: string
  enlace: string
  /** Quien lo escribió, si es un mensaje o una publicación. */
  autor: string | null
  /** Cuándo se escribió (`aaaa-mm-ddThh:mm:ss`), si se sabe. */
  fecha: string | null
}

/** Un recordatorio para confirmar o descartar. */
export interface PendingReminder {
  id: number
  titulo: string
  materia: string | null
  vence: string
  fuente: ReminderSource | null
}

/** Un cambio de fecha detectado (prórroga, o un vencimiento que cambió en MIeL). */
export interface ProposedChange {
  id: number
  titulo: string
  materia: string | null
  vence: string
  propuesta: string
  /** La frase donde apareció la fecha nueva. */
  frase: string | null
}

export type NewsKind = 'mensaje' | 'foro' | 'correccion' | 'practica'

/** Una novedad de docentes: un mensaje, una publicación del foro, una corrección o una práctica nueva. */
export interface NewsItem {
  /** Único dentro del panel, por ejemplo `mensaje:70002`. */
  key: string
  tipo: NewsKind
  titulo: string
  /** Quien lo mandó o, en una corrección, el estado y la nota. */
  detalle: string
  materia: string | null
  /** Cuándo lo vio la app (ISO): ordena la lista. */
  vistoEl: string
  enlace: string | null
  /** Llegó después de la última vez que se cerró la app. */
  nuevo: boolean
}

/** Lo que llegó mientras no estabas: desde que se escondió la ventana o se salió de la app. */
export interface WhileClosed {
  /** Cuándo se escondió la ventana o se salió de la app por última vez (ISO). */
  desde: string
  mensajes: number
  publicaciones: number
  practicas: number
  correcciones: number
}

export interface PanelData {
  proximas: UpcomingDelivery[]
  porVerificar: PendingReminder[]
  prorrogas: ProposedChange[]
  novedades: NewsItem[]
  /** `null` si no llegó nada, o si es la primera vez que se abre la app. */
  mientrasCerrada: WhileClosed | null
}
