/**
 * Estado de la sincronización tal como lo ve la interfaz. Las fechas van como texto ISO.
 *
 * - `stopped`: no hay sesión iniciada, así que no se sincroniza.
 * - `waiting`: esperando la próxima vuelta automática.
 * - `running`: hay una vuelta en curso; `manual` si la pidió el usuario.
 * - `manualOnly`: la sincronización automática está apagada; solo corre con el botón.
 */
export type SyncState =
  | { status: 'stopped' }
  | { status: 'waiting'; nextAt: string; lastAt: string | null; lastError: string | null }
  | { status: 'running'; manual: boolean; lastAt: string | null }
  | { status: 'manualOnly'; lastAt: string | null; lastError: string | null }
