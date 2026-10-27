/**
 * Notificaciones: los avisos de Windows y el historial que se ve en la app.
 *
 * - `recordatorio`: se detectó una fecha de entrega para verificar.
 * - `entrega`: una entrega confirmada se acerca (3 días, 1 día, 3 horas antes).
 * - `prorroga`: posible cambio de fecha de una entrega.
 * - `practica`: hay una práctica nueva.
 * - `docente`: un mensaje o una publicación de un docente.
 * - `correccion`: se cargó una corrección (cambió el estado o la nota).
 * - `freno`: la sincronización se detuvo.
 * - `registrada`: una entrega hecha desde Colmena ya figura en MIeL.
 * - `material`: terminó de bajarse el material de una materia ("Material cargado").
 */
export type NotificationKind = 'recordatorio' | 'entrega' | 'prorroga' | 'practica' | 'docente' | 'correccion' | 'freno' | 'registrada' | 'material'

export interface AppNotification {
  id: number
  tipo: NotificationKind
  titulo: string
  cuerpo: string
  /** Ruta de MIeL relacionada, si la hay. */
  enlace: string | null
  /** ISO. */
  creadaEl: string
  leida: boolean
}

/** Aviso en la app, para una novedad que llegó con la ventana al frente. */
export interface Toast {
  tipo: NotificationKind
  titulo: string
  cuerpo: string
  enlace: string | null
}

/** Pantallas a las que la lógica puede pedir ir, por ejemplo al tocar un aviso de Windows. */
export type AppSection = 'panel' | 'notificaciones' | 'material'
