/**
 * El largo máximo del texto de un mensaje, igual que `MAX_TEXTO` en `src-tauri/src/escritura.rs`.
 * shortcut: la página de MIeL no limita el texto; 5000 caracteres alcanzan para un mensaje. Ajustarlo si MIeL corta antes.
 */
export const MAX_TEXTO = 5000

/** El largo máximo del asunto, igual que `MAX_ASUNTO` en `src-tauri/src/escritura.rs`. */
export const MAX_ASUNTO = 200

/** A quién se le escribe: un docente (`tutor`) o todos los docentes de la comisión (`tutores`, con `0`). */
export interface Destinatario {
  tipo: 'tutor' | 'tutores'
  id: string
}

/** Un docente de la lista de Redactar, como `APELLIDO, NOMBRE`; el de `tutores` es "Todos los tutores". */
export interface Docente extends Destinatario {
  nombre: string
}

/** Responder un mensaje de la bandeja de entrada, a quien lo escribió. */
export interface PedidoDeRespuesta {
  comisionId: string
  mensajeId: string
  texto: string
  /** Mandarlo aunque uno igual haya quedado sin confirmar y no aparezca en enviados: lo pide la persona, aparte. */
  mandarIgual?: boolean
}

/** Un mensaje nuevo a un docente o a todos los docentes de la comisión. */
export interface PedidoDeMensaje {
  comisionId: string
  destinatario: Destinatario
  asunto: string
  texto: string
  /** Como en `PedidoDeRespuesta`. */
  mandarIgual?: boolean
}

/** Cómo figura en la bandeja de enviados de MIeL un mensaje que salió. */
export interface MensajeEnMiel {
  id: string
  /** Fecha y hora de MIeL, como `aaaa-mm-ddThh:mm:ss`. */
  fecha: string
}

/**
 * - `enviado`: salió y figura en la bandeja de enviados, con su texto.
 * - `sinConfirmar`: salió hacia MIeL pero no se sabe si llegó. Al volver a intentarlo en esa materia, primero se lo
 *   busca en enviados: si está y es a la misma persona con el mismo texto, no sale de nuevo. Queda anotado en la base.
 * - `anteriorSinEncontrar`: no salió, porque uno igual quedó sin confirmar y no aparece en enviados. Sale de nuevo
 *   solo si se pide con `mandarIgual`.
 */
export type ResultadoDeMensaje =
  | { estado: 'enviado'; enMiel: MensajeEnMiel }
  | { estado: 'sinConfirmar'; detalle: string }
  | { estado: 'anteriorSinEncontrar'; detalle: string }
