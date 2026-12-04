import { MAX_ASUNTO, MAX_TEXTO, type Docente, type MensajeEnMiel, type ResultadoDeMensaje } from '../../../shared/mensajes'
import { personName } from './materias'

/** En qué paso está el diálogo para responder o redactar un mensaje. */
export type MessageStep =
  | { name: 'escribir' }
  /** `error`: por qué no salió el último intento; no se mandó nada. */
  | { name: 'confirmar'; error: string | null }
  /** `token`: el número de esta confirmación, para que no salga dos veces. `mandarIgual`: lo pidió la persona. */
  | { name: 'enviando'; token: string; mandarIgual: boolean }
  | { name: 'enviado'; enMiel: MensajeEnMiel }
  /** Salió hacia MIeL, pero no figura en enviados. */
  | { name: 'sinConfirmar'; detalle: string }
  /** No salió: uno igual quedó sin confirmar y no aparece en enviados. */
  | { name: 'anteriorSinEncontrar'; detalle: string }

export type MessageEvent =
  /** "Enviar": se muestra todo lo que va a salir. */
  | { type: 'enviar' }
  /** Desde la confirmación, de vuelta al texto. */
  | { type: 'editar' }
  | { type: 'aceptar'; token: string }
  /** Revisado en MIeL, mandarlo aunque uno igual haya quedado sin confirmar. */
  | { type: 'mandarIgual'; token: string }
  | { type: 'resultado'; resultado: ResultadoDeMensaje }
  | { type: 'noEnviado'; error: string }

export const FIRST_MESSAGE_STEP: MessageStep = { name: 'escribir' }

/** El paso siguiente. Un evento que no corresponde al paso en que está no cambia nada: así un segundo "Enviar" no hace nada. */
export function messageStep(step: MessageStep, event: MessageEvent): MessageStep {
  switch (event.type) {
    case 'enviar':
      return step.name === 'escribir' ? { name: 'confirmar', error: null } : step
    case 'editar':
      return step.name === 'confirmar' ? FIRST_MESSAGE_STEP : step
    case 'aceptar':
      return step.name === 'confirmar' ? { name: 'enviando', token: event.token, mandarIgual: false } : step
    case 'mandarIgual':
      return step.name === 'anteriorSinEncontrar' ? { name: 'enviando', token: event.token, mandarIgual: true } : step
    case 'resultado':
      if (step.name !== 'enviando') return step
      switch (event.resultado.estado) {
        case 'enviado':
          return { name: 'enviado', enMiel: event.resultado.enMiel }
        case 'sinConfirmar':
          return { name: 'sinConfirmar', detalle: event.resultado.detalle }
        case 'anteriorSinEncontrar':
          return { name: 'anteriorSinEncontrar', detalle: event.resultado.detalle }
      }
    case 'noEnviado':
      return step.name === 'enviando' ? { name: 'confirmar', error: event.error } : step
  }
}

/** Por qué no se puede mandar el texto, contado como lo cuenta el proceso principal; `null` si está bien. */
export function textProblem(texto: string): string | null {
  if (texto.trim() === '') return 'Escribí el mensaje.'
  if (texto.length > MAX_TEXTO) return `El mensaje pasa los ${MAX_TEXTO} caracteres: acortalo.`
  return null
}

/** Por qué no se puede mandar el asunto; `null` si está bien. */
export function subjectProblem(asunto: string): string | null {
  if (asunto.trim() === '') return 'Falta el asunto.'
  if (asunto.length > MAX_ASUNTO) return `El asunto pasa los ${MAX_ASUNTO} caracteres: acortalo.`
  // Lo mismo que rechaza Rust (`char::is_control`): un tabulador pegado, por ejemplo.
  if (/[\u0000-\u001f\u007f-\u009f]/.test(asunto)) return 'El asunto va en un renglón, sin tabulaciones.'
  return null
}

/** "Ana Docente", o "Todos los docentes de la materia" para `tutores`; en medio de una oración, con minúscula. */
export function recipientName(d: Docente, enFrase = false): string {
  if (d.tipo !== 'tutores') return personName(d.nombre)
  return enFrase ? 'todos los docentes de la materia' : 'Todos los docentes de la materia'
}

/** Para el valor de un desplegable: el tipo y el número juntos. */
export const recipientKey = (d: Pick<Docente, 'tipo' | 'id'>) => `${d.tipo}:${d.id}`

/** La bandeja de enviados de MIeL de esa materia. */
export const sentBoxPath = (comisionId: string) => `/mensajeria/salida/comision/${comisionId}`

/** Un mensaje de la bandeja de enviados de MIeL. */
export const sentMessagePath = (comisionId: string, id: string) => `/mensajeria/verSalida/comision/${comisionId}/pag/1/from/salida/id/${id}`

/** Los errores del proceso principal vienen sin punto final; en la pantalla van como oración. */
export const withPeriod = (text: string) => (/[.!?]$/.test(text.trim()) ? text.trim() : `${text.trim()}.`)
