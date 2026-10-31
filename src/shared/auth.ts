/**
 * Estado de la sesión de MIeL tal como lo ve la interfaz.
 *
 * - `signedOut`: no hay credenciales cargadas. `detalle` explica un intento que falló sin respuesta de MIeL.
 * - `signingIn`: hay un inicio de sesión en curso.
 * - `signedIn`: MIeL aceptó la sesión.
 * - `rejected`: MIeL rechazó usuario o contraseña. La app no reintenta sola. `manual` si fue
 *   lo que el usuario acababa de escribir; si no, eran las credenciales guardadas.
 * - `blocked`: MIeL informó que el usuario está bloqueado.
 * - `offline`: hay credenciales guardadas pero no se pudo hablar con MIeL.
 *
 * `nombre` es el de la persona como lo muestra MIeL ("APELLIDO, NOMBRES"); llega con la primera
 * vuelta, así que al principio puede faltar.
 */
/** A qué MIeL se entra: el de la carrera o el del curso de ingreso (mielingreso.unlam.edu.ar). */
export type SitioMiel = 'miel' | 'ingreso'

export type AuthState =
  | { status: 'signedOut'; detalle?: string }
  | { status: 'signingIn'; usuario: string }
  | { status: 'signedIn'; usuario: string; nombre?: string | null }
  | { status: 'rejected'; usuario: string; manual: boolean }
  | { status: 'blocked'; usuario: string }
  | { status: 'offline'; usuario: string; detalle: string; nombre?: string | null }
