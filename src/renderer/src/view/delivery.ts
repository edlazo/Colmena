import type { BrakeState } from '../../../shared/brake'
import { MAX_BYTES, type ComprobanteDeEntrega, type EntregaEnMiel, type EnvioDeEntrega, type FormularioDeEntrega, type ResultadoDeEntrega } from '../../../shared/entregas'
import type { PasoDePractica, PracticaDeMateria } from '../../../shared/materias'
import { grupo, modalidad } from './materias'
import { parseLocal } from './time'

export { MAX_BYTES }

/** Por qué no se toma lo que se soltó en la zona, o `null` si es un solo archivo. */
export function dropProblem(count: number, isFolder: boolean): string | null {
  if (count > 1) return 'Soltaste varios archivos. MIeL acepta uno solo por entrega: juntalos en un .zip o elegí uno.'
  if (isFolder) return 'Soltaste una carpeta. Comprimila en un .zip y soltá ese archivo.'
  return null
}

/** Por qué no se puede entregar el archivo, o `null` si está listo. */
export function fileProblem(bytes: number): string | null {
  if (bytes === 0) return 'El archivo está vacío. Abrilo para revisar que se haya guardado bien y elegilo de nuevo.'
  if (bytes > MAX_BYTES) return `Pesa ${fileSize(bytes - MAX_BYTES)} más de lo que acepta MIeL. Comprimilo o dividilo, y elegí otro archivo.`
  return null
}

/** El peso de un archivo como se lee en pantalla: "0 bytes", "850 KB", "2,4 MB", "45 MB", "1,3 GB". */
export function fileSize(bytes: number): string {
  if (bytes < 1024) return bytes === 1 ? '1 byte' : `${bytes} bytes`
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
  const [value, unit] = bytes < 1024 ** 3 ? [bytes / 1024 ** 2, 'MB'] : [bytes / 1024 ** 3, 'GB']
  return `${value.toFixed(1).replace('.', ',').replace(/,0$/, '')} ${unit}`
}

const pad = (n: number) => String(n).padStart(2, '0')

/** Las entregas que ya tiene la práctica y el día de la última, como `29/09` si se sabe. */
function previous(p: PracticaDeMateria): { count: number; hay: boolean; dia: string | null } {
  const entregas = p.historial.filter((paso): paso is Extract<PasoDePractica, { tipo: 'entrega' }> => paso.tipo === 'entrega')
  // El historial va de la más nueva a la más vieja; sin historial, la lista de prácticas igual dice si hubo una.
  const fecha = entregas[0]?.fecha || p.entrega
  const date = fecha && /^\d{4}-\d{2}-\d{2}/.test(fecha) ? parseLocal(fecha) : null
  return { count: entregas.length, hay: Boolean(fecha), dia: date ? `${pad(date.getDate())}/${pad(date.getMonth() + 1)}` : null }
}

/** Lo que conviene saber de la práctica antes de entregar: si es grupal y si ya tiene entregas. */
export function practiceNotes(p: PracticaDeMateria): { grupal: string | null; previa: string | null } {
  const team = grupo(p.historial)
  const grupal = modalidad(p) === 'Grupal'
  const prev = previous(p)
  const numero = deliveryOrdinal(p)
  return {
    grupal: grupal ? (team ? `Es grupal: se entrega por el ${team}. Vale para todo el grupo.` : 'Es grupal: la entrega vale para todo tu grupo.') : null,
    previa: prev.hay
      ? `${grupal ? 'Tu grupo ya entregó' : 'Ya entregaste'}${prev.dia ? ` el ${prev.dia}` : ''}. Esto queda como ${numero} y la anterior no se borra.`
      : null
  }
}

/** Cuál sería la próxima entrega: "1.ª entrega", "2.ª entrega" u "otra entrega" si no se sabe cuántas hubo. */
export function deliveryOrdinal(p: PracticaDeMateria): string {
  const prev = previous(p)
  if (!prev.hay) return '1.ª entrega'
  return prev.count > 0 ? `${prev.count + 1}.ª entrega` : 'otra entrega'
}

/** El renglón "Número de entrega" de la confirmación: "1.ª entrega", o cuál es y que la anterior queda. */
export function deliveryNumber(p: PracticaDeMateria): string {
  const prev = previous(p)
  if (!prev.hay) return '1.ª entrega'
  const numero = deliveryOrdinal(p)
  return `${numero.charAt(0).toUpperCase()}${numero.slice(1)}. ${prev.dia ? `La del ${prev.dia}` : 'La anterior'} queda guardada en MIeL.`
}

/** Los segundos para deshacer después de confirmar. */
export const UNDO_SECONDS = 10

/** Lo que lee el lector de pantalla durante la cuenta: al empezar y en los últimos 3 segundos, no cada segundo. */
export function countdownAnnouncement(left: number): string {
  if (left < UNDO_SECONDS && left > 3) return ''
  return left === 1 ? 'Queda 1 segundo' : `Quedan ${left} segundos`
}

/**
 * Cuántos segundos quedan para deshacer, de `UNDO_SECONDS` a 0. Los tiempos van en
 * `performance.now()`: si Windows cambia la hora en el medio, la cuenta no salta.
 */
export const secondsLeft = (startedAt: number, now: number) => Math.max(0, Math.ceil((startedAt + UNDO_SECONDS * 1000 - now) / 1000))

/**
 * Por qué no se puede pedir nada a MIeL ahora, o `null` si se puede. Esperar no siempre alcanza:
 * con el freno activado hay que tocar "Reanudar". `para`: lo que se quiere hacer, como "entregar".
 */
export function brakeBlock(state: BrakeState | null, para = 'entregar'): string | null {
  if (!state || state.status === 'running') return null
  if (state.status === 'stopped' && state.until === null) {
    return `El freno de emergencia está activado: ${state.motivo} Para ${para}, tocá "Reanudar".`
  }
  return `Colmena no está pidiendo nada a MIeL por ahora: ${state.motivo} Cuando vuelva, vas a poder seguir.`
}

/**
 * Los grupos que se pueden elegir. "Otro grupo" (el `0`) queda afuera: en MIeL pide datos que acá
 * no están, así que esa entrega se hace desde MIeL.
 */
export const groupChoices = (form: FormularioDeEntrega) => form.grupos.filter((g) => g.id !== '0')

/** En qué paso está el diálogo "Entregar práctica". */
export type DeliveryStep =
  | { name: 'archivo'; error: string | null }
  | { name: 'leyendo' }
  | { name: 'confirmar'; form: FormularioDeEntrega }
  /** `envio`: lo que se confirmó, con su número para que no salga dos veces. */
  | { name: 'cuenta'; form: FormularioDeEntrega; startedAt: number; envio: EnvioDeEntrega }
  | { name: 'cancelada'; form: FormularioDeEntrega; motivo: string | null }
  /** Llegó a 0: ya no se puede deshacer. */
  | { name: 'enviando'; form: FormularioDeEntrega; envio: EnvioDeEntrega }
  /** `enMiel`: cómo figura en MIeL después de comprobarla; `null` en modo simulación. */
  | { name: 'enviada'; form: FormularioDeEntrega; comprobante: ComprobanteDeEntrega; enMiel: EntregaEnMiel | null }
  /** Salió, pero no se sabe si llegó: no se ofrece volver a mandarla. */
  | { name: 'sinConfirmar'; form: FormularioDeEntrega; comprobante: ComprobanteDeEntrega; detalle: string }
  /** El proceso principal no la dejó salir: no se mandó nada. */
  | { name: 'noEnviada'; form: FormularioDeEntrega; error: string }

export type DeliveryEvent =
  /** "Continuar": se lee el formulario de MIeL. */
  | { type: 'continuar' }
  /** Llegó el formulario, o `null` si MIeL no lo muestra. */
  | { type: 'leido'; form: FormularioDeEntrega | null }
  | { type: 'fallo'; error: string }
  /** Se eligió otro archivo, o se volvió a elegirlo desde la confirmación. */
  | { type: 'cambiarArchivo' }
  | { type: 'confirmar'; at: number; envio: EnvioDeEntrega }
  | { type: 'tick'; at: number }
  | { type: 'deshacer'; motivo: string | null }
  /** Desde "Entrega cancelada" o "No se envió", de vuelta a la confirmación. */
  | { type: 'volver' }
  | { type: 'enviada'; comprobante: ComprobanteDeEntrega; enMiel: EntregaEnMiel | null }
  | { type: 'sinConfirmar'; comprobante: ComprobanteDeEntrega; detalle: string }
  | { type: 'noEnviada'; error: string }

export const FIRST_STEP: DeliveryStep = { name: 'archivo', error: null }

/** El evento que corresponde a lo que respondió el proceso principal al enviar. */
export function resultEvent(resultado: ResultadoDeEntrega): DeliveryEvent {
  if (resultado.estado === 'sinConfirmar') return { type: 'sinConfirmar', comprobante: resultado.comprobante, detalle: resultado.detalle }
  return { type: 'enviada', comprobante: resultado.comprobante, enMiel: resultado.estado === 'registrada' ? resultado.enMiel : null }
}

/**
 * El paso siguiente. Un evento que no corresponde al paso en que está no cambia nada: así un
 * "Deshacer" tardío, un segundo "Confirmar" o un aviso del freno durante el envío no hacen nada.
 */
export function deliveryStep(step: DeliveryStep, event: DeliveryEvent): DeliveryStep {
  switch (event.type) {
    case 'continuar':
      return step.name === 'archivo' ? { name: 'leyendo' } : step
    case 'leido':
      if (step.name !== 'leyendo') return step
      if (!event.form) return { name: 'archivo', error: 'MIeL no muestra el formulario de entrega de esta práctica: puede que ya no acepte entregas. Revisala en MIeL.' }
      if (event.form.grupal && groupChoices(event.form).length === 0) {
        return { name: 'archivo', error: 'Es grupal y MIeL no muestra un grupo tuyo para elegir: esta entrega hacela desde MIeL.' }
      }
      return { name: 'confirmar', form: event.form }
    case 'fallo':
      return step.name === 'leyendo' ? { name: 'archivo', error: event.error } : step
    case 'cambiarArchivo':
      return step.name === 'archivo' || step.name === 'confirmar' ? FIRST_STEP : step
    case 'confirmar':
      return step.name === 'confirmar' ? { name: 'cuenta', form: step.form, startedAt: event.at, envio: event.envio } : step
    case 'tick':
      return step.name === 'cuenta' && secondsLeft(step.startedAt, event.at) === 0 ? { name: 'enviando', form: step.form, envio: step.envio } : step
    case 'deshacer':
      return step.name === 'cuenta' ? { name: 'cancelada', form: step.form, motivo: event.motivo } : step
    case 'volver':
      return step.name === 'cancelada' || step.name === 'noEnviada' ? { name: 'confirmar', form: step.form } : step
    case 'enviada':
      return step.name === 'enviando' ? { name: 'enviada', form: step.form, comprobante: event.comprobante, enMiel: event.enMiel } : step
    case 'sinConfirmar':
      return step.name === 'enviando' ? { name: 'sinConfirmar', form: step.form, comprobante: event.comprobante, detalle: event.detalle } : step
    case 'noEnviada':
      return step.name === 'enviando' ? { name: 'noEnviada', form: step.form, error: event.error } : step
  }
}
