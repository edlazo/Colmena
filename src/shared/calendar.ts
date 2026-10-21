/** La conexión con Google Calendar, como la ve la sección de Cuenta. Las fechas, como texto ISO. */
export type CalendarState =
  /** Esta versión se armó sin el cliente de Google: no se puede conectar. */
  | { status: 'unavailable' }
  | { status: 'disconnected' }
  /**
   * Se desconectó, pero el calendario "Colmena" quedó en Google: no había internet, o Google ya no
   * daba permiso. Sus avisos siguen llegando hasta que se borre a mano.
   */
  | { status: 'leftover'; reason: 'offline' | 'expired' }
  /** Se abrió el navegador para autorizar a Colmena. */
  | { status: 'connecting' }
  /**
   * `email`: la cuenta de Google. `eventos`: cuántas entregas hay en el calendario. `error`: la
   * última sincronización falló; se vuelve a intentar después de la próxima vuelta.
   */
  | { status: 'connected'; email: string | null; eventos: number; syncedAt: string | null; error: string | null }
  /** Google quitó el permiso (se revocó, o se cambió la contraseña): hay que volver a conectar. `syncedAt`: la última carga. */
  | { status: 'expired'; email: string | null; syncedAt: string | null }
