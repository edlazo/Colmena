/**
 * Lo más que acepta MIeL por entrega.
 * shortcut: MIeL dice "hasta 40 MB" y no sabemos si cuenta 40 × 1024 × 1024 o 40.000.000 bytes; confirmarlo con la primera entrega real.
 */
export const MAX_BYTES = 40 * 1024 * 1024

/**
 * El largo máximo del mensaje para el docente.
 * shortcut: MIeL no muestra un límite; 2000 caracteres alcanzan para un mensaje. Ajustarlo si MIeL corta antes.
 */
export const MAX_MENSAJE = 2000

/** Una opción de un desplegable del formulario de entrega de MIeL. */
export interface OpcionDeEntrega {
  id: string
  nombre: string
}

/** El formulario de entrega de una práctica, leído de MIeL en el momento de entregar. */
export interface FormularioDeEntrega {
  /** Lo que MIeL manda como `codPractica`. */
  codPractica: string
  /** A quién va la entrega, como `APELLIDO, NOMBRE`. El `0` es "Todos los docentes de la comisión". */
  docentes: OpcionDeEntrega[]
  /** MIeL marca sola la casilla "Entrega grupal" cuando la práctica lo es. */
  grupal: boolean
  /** Los grupos que ofrece MIeL: el del alumno y, con `0`, "Otro grupo". Vacío si no se puede entregar en grupo. */
  grupos: OpcionDeEntrega[]
}

/** Lo que la ventana pide entregar. El archivo va aparte: el puente lo pasa como ruta. */
export interface PedidoDeEntrega {
  comisionId: string
  practicaId: string
  /** El `id` de uno de los docentes del formulario. */
  docente: string
  /** El `id` del grupo, solo en las grupales. */
  grupo: string | null
  mensaje: string
}

/** Lo que salió (o hubiera salido, en simulación) hacia MIeL. */
export interface ComprobanteDeEntrega {
  /** Cuándo, como `aaaa-mm-ddThh:mm` en hora local. */
  fecha: string
  archivo: string
  bytes: number
  /** En modo simulación no se manda nada a MIeL. */
  simulada: boolean
}

/**
 * Cada confirmación de la ventana: su número, para que la misma entrega no salga dos veces, y si
 * se confirmó viendo el modo simulación.
 */
export interface EnvioDeEntrega {
  token: string
  simulada: boolean
}

/** Cómo figura la entrega en el historial de la práctica en MIeL. */
export interface EntregaEnMiel {
  /** Fecha y hora de MIeL, como `aaaa-mm-ddThh:mm:ss`. */
  fecha: string
  /** 2 para "2º ENTREGA"; `null` si MIeL no la numera. */
  numero: number | null
}

export type ResultadoDeEntrega =
  /** Modo simulación: no salió nada. */
  | { estado: 'simulada'; comprobante: ComprobanteDeEntrega }
  /** Salió y, al volver a leer la práctica, ya figura en MIeL. */
  | { estado: 'registrada'; comprobante: ComprobanteDeEntrega; enMiel: EntregaEnMiel }
  /** Salió hacia MIeL, pero no se sabe si llegó: no respondió, o todavía no figura. No se vuelve a mandar. */
  | { estado: 'sinConfirmar'; comprobante: ComprobanteDeEntrega; detalle: string }
