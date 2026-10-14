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
 */
export type AuthState =
  | { status: 'signedOut'; detalle?: string }
  | { status: 'signingIn'; usuario: string }
  | { status: 'signedIn'; usuario: string }
  | { status: 'rejected'; usuario: string; manual: boolean }
  | { status: 'blocked'; usuario: string }
  | { status: 'offline'; usuario: string; detalle: string }
