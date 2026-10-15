import type { ReminderStatus } from './panel'

/**
 * Lo que muestra la pantalla de materias. Las fechas de MIeL y de los recordatorios van como
 * `aaaa-mm-dd` o `aaaa-mm-ddThh:mm[:ss]` en hora local. Los enlaces son rutas de MIeL: la
 * interfaz los abre con `miel.open`.
 */

/** Una materia de la lista, con el interruptor para seguirla. */
export interface MateriaResumen {
  /** Número de comisión en MIeL. */
  id: string
  nombre: string
  /** Código de la materia, por ejemplo `3621`. */
  codigo: string
  /** Código de la comisión, por ejemplo `01-1300`. */
  comision: string
  /** Las que no se siguen no se leen. Las que no son de la carrera, como Tutorías, arrancan sin seguir. */
  seguida: boolean
  /** Recordatorios por verificar o confirmados que todavía no vencieron. */
  pendientes: number
  /** El más cercano de esos recordatorios. */
  proxima: { titulo: string; vence: string } | null
}

/** Un paso del historial de una práctica: una entrega o una corrección. */
export type PasoDePractica =
  | { tipo: 'entrega'; fecha: string; numero: number | null; archivo: string | null; grupo: string | null; mensaje: string | null }
  | {
      tipo: 'correccion'
      fecha: string
      estado: string | null
      nota: string | null
      observaciones: string | null
      corrector: string | null
    }

export interface PracticaDeMateria {
  id: string
  nombre: string
  unidad: string
  /** `Obligatoria`, `Opcional` o lo que muestre MIeL. */
  tipo: string
  vencimiento: string | null
  entrega: string | null
  correccion: string | null
  estado: string | null
  nota: string | null
  /** De la más nueva a la más vieja. Vacío si la app todavía no abrió el detalle. */
  historial: PasoDePractica[]
  enlace: string
}

/** Un mensaje de un docente. Sin abrir todavía, `texto` y `rol` son `null`. */
export interface MensajeDeMateria {
  id: string
  fecha: string
  remitente: string
  rol: string | null
  asunto: string
  texto: string | null
  enlace: string
}

/** Una publicación de un docente en el foro. */
export interface PublicacionDeMateria {
  id: string
  tema: string
  autor: string
  fecha: string
  texto: string
  enlace: string
}

export type EventoDeMateria = {
  fecha: string
  nombre: string
  lugar: string
  horario: string
}

export type RecordatorioDeMateria = {
  id: number
  titulo: string
  vence: string
  estado: ReminderStatus
  /** La práctica enlazada, si hay. */
  practicaId: string | null
  formato: string | null
}

export interface MateriaDetalle extends MateriaResumen {
  practicas: PracticaDeMateria[]
  /** Lo más reciente primero. */
  mensajes: MensajeDeMateria[]
  publicaciones: PublicacionDeMateria[]
  eventos: EventoDeMateria[]
  /** Los descartados no están. */
  recordatorios: RecordatorioDeMateria[]
}
