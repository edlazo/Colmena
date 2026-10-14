/**
 * Estado del freno de emergencia tal como lo ve la interfaz. Las fechas van como texto ISO.
 *
 * - `running`: se puede consultar MIeL.
 * - `cooling`: hubo errores seguidos; no sale ninguna petición hasta `until`.
 * - `stopped`: el freno saltó. Con `until` vuelve solo a esa hora (los límites diarios);
 *   sin `until` sigue detenido hasta que el usuario toque "Reanudar".
 */
export type BrakeState =
  | { status: 'running' }
  | { status: 'cooling'; motivo: string; until: string }
  | { status: 'stopped'; motivo: string; since: string; until: string | null }
