import type { AuthState } from '../../../shared/auth'

/**
 * El recorrido guiado: se muestra una vez por PC a quien todavía no lo vio, y se puede volver a ver
 * desde Cuenta. Cada paso resalta el elemento con `data-tour="<anchor>"`; sin `anchor`, va centrado.
 */
export interface PasoDelRecorrido {
  anchor: string | null
  titulo: string
  texto: string
  /** De qué lado del elemento va el globo. Los de la barra lateral, a la derecha: abajo taparían la sección siguiente. */
  lado?: 'right' | 'bottom'
}

type EstadoDeSesion = AuthState['status'] | null

const iniciada = (estado: EstadoDeSesion) => estado === 'signedIn' || estado === 'offline'

/**
 * El último estado firme de la sesión: 'signingIn' es de paso. Se pasa por él al abrir la app, al
 * reintentar y cada vez que la sesión de MIeL vence y se vuelve a entrar en segundo plano.
 */
export const estadoFirme = (anterior: EstadoDeSesion, nuevo: EstadoDeSesion): EstadoDeSesion => (nuevo === 'signingIn' ? anterior : nuevo)

/**
 * Si hay que pedir el recorrido: cuando la sesión queda iniciada viniendo de no tenerla (al abrir la
 * app o al entrar desde la pantalla de entrada), si nunca se vio en esta PC. Volver a entrar en
 * segundo plano no lo pide de nuevo.
 */
export const pedirRecorrido = (firmeAnterior: EstadoDeSesion, nuevo: EstadoDeSesion, visto: boolean): boolean =>
  !visto && iniciada(nuevo) && !iniciada(firmeAnterior)

/** Si el recorrido terminó por la persona (lo completó o lo salteó) y no porque lo cortó la app. */
export const quedoVisto = (motivo: string | undefined): boolean => motivo !== 'api' && motivo !== 'replaced'

export const RECORRIDO: readonly PasoDelRecorrido[] = [
  {
    anchor: null,
    titulo: 'Bienvenido a Colmena',
    texto: 'Colmena revisa tu MIeL sola y junta en un lugar las prácticas, los mensajes, los foros y el material de tus materias. Te muestro dónde está cada cosa.'
  },
  {
    anchor: 'panel',
    lado: 'right',
    titulo: 'Panel',
    texto: 'Lo que viene: las próximas entregas, lo que llegó de los docentes y las fechas por verificar.'
  },
  {
    anchor: 'materias',
    lado: 'right',
    titulo: 'Materias',
    texto: 'Cada materia que seguís, con sus prácticas, mensajes, foros, calendario y material. Desde una práctica se entrega.'
  },
  {
    anchor: 'material',
    lado: 'right',
    titulo: 'Material',
    texto: 'El material de todas tus materias, bajado a la PC. Lo podés buscar, también adentro de los PDF.'
  },
  {
    anchor: 'recordatorios',
    lado: 'right',
    titulo: 'Recordatorios',
    texto: 'Colmena encuentra fechas en los mensajes y las prácticas. Confirmalas o descartalas, y sumá las tuyas.'
  },
  {
    anchor: 'notificaciones',
    lado: 'right',
    titulo: 'Notificaciones',
    texto: 'El historial de los avisos: novedades de los docentes, correcciones y entregas que se acercan.'
  },
  {
    anchor: 'sincronizacion',
    lado: 'right',
    titulo: 'Sincronización',
    texto: 'Colmena revisa MIeL sola varias veces por día, sin cargarlo. Si algo anda mal, se frena y te avisa acá.'
  },
  {
    anchor: 'cuenta',
    lado: 'bottom',
    titulo: 'Cuenta',
    texto: 'Elegí qué materias seguir, conectá Google Calendar para que las entregas te avisen en el celular y manejá el modo simulación.'
  },
  {
    anchor: null,
    titulo: 'Listo',
    texto: 'Colmena sigue funcionando junto al reloj aunque cierres la ventana. Este recorrido lo podés ver de nuevo desde Cuenta.'
  }
]
