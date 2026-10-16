import type { ReminderSource, ReminderStatus } from './panel'

/**
 * Lo que muestra la pantalla de recordatorios. Las fechas van como `aaaa-mm-ddThh:mm` en hora
 * local; la de una entrega en MIeL puede traer solo el día, o un texto si MIeL no mostró una fecha.
 */
export interface Recordatorio {
  id: number
  titulo: string
  materia: string | null
  vence: string
  estado: ReminderStatus
  /** `manual` si lo creó el usuario; `miel` si se detectó en MIeL. */
  origen: 'manual' | 'miel'
  formato: string | null
  notas: string | null
  /** La comisión de la materia, si tiene. */
  comisionId: string | null
  /** La práctica enlazada, si hay y está guardada: el nombre y el número en MIeL. */
  practica: string | null
  practicaId: string | null
  /** Si la práctica enlazada es grupal: alguna entrega fue de un grupo, o lo dice el nombre. */
  grupal: boolean
  /** Cuándo se entregó la práctica enlazada, según MIeL. */
  entregadaEl: string | null
  /** Posible prórroga: la fecha nueva queda propuesta hasta que el usuario decida. */
  propuesta: { vence: string; frase: string | null } | null
  /** De dónde salió, si se detectó en MIeL. */
  fuente: ReminderSource | null
}

/** Lo que se escribe en el editor. La materia solo se elige al crear uno nuevo. */
export interface DatosDeRecordatorio {
  titulo: string
  vence: string
  comisionId: string | null
  formato: string | null
  notas: string | null
}
