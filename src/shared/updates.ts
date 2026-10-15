/**
 * Las actualizaciones de la app. `current` es la versión instalada; `latest`, la nueva que se
 * está bajando o que ya está lista. Las fechas van como texto ISO.
 */
export type UpdateState =
  /** En desarrollo: solo la app instalada se actualiza. */
  | { status: 'disabled'; current: string }
  | { status: 'idle'; current: string; checkedAt: string | null }
  | { status: 'checking'; current: string }
  | { status: 'downloading'; current: string; latest: string; percent: number }
  /** Bajada y lista: se instala con "Actualizar", o sola la próxima vez que se sale de la app. */
  | { status: 'ready'; current: string; latest: string }
  | { status: 'error'; current: string; checkedAt: string | null; error: string }
