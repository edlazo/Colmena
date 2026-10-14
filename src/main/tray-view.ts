import type { BrakeState } from '../shared/brake'
import type { SyncState } from '../shared/sync'
// La misma lectura del estado que la tarjeta de sincronización de la ventana.
import { syncView, type SyncTone } from '../renderer/src/view/syncView'

export type TrayIcon = 'bandeja' | 'bandeja-sincronizando' | 'bandeja-pausa' | 'bandeja-frenada' | 'bandeja-error'

/** Lo que muestra el ícono junto al reloj y su menú. */
export interface TrayView {
  icon: TrayIcon
  /** Primera línea del menú y texto al pasar el mouse: el estado en palabras. */
  status: string
  canSyncNow: boolean
  /** "Reanudar" cuando el freno espera a la persona; "Detener todo" en cualquier otro caso. */
  brakeAction: 'stop' | 'resume'
}

/** Windows corta el texto del ícono a 127 caracteres. */
const TOOLTIP_MAX = 127

export function trayView(sync: SyncState | null, brake: BrakeState | null, now: Date = new Date()): TrayView {
  const brakeAction = brake?.status === 'stopped' && brake.until === null ? 'resume' : 'stop'
  const view = syncView(sync, brake, now)
  if (view === null) return { icon: 'bandeja', status: 'Colmena: sin sesión iniciada', canSyncNow: false, brakeAction }

  const byTone: Record<SyncTone, { icon: TrayIcon; status: string }> = {
    ok: { icon: 'bandeja', status: `Colmena: próxima vuelta ${view.next}` },
    running: { icon: 'bandeja-sincronizando', status: 'Colmena: sincronizando…' },
    paused:
      brake?.status === 'cooling'
        ? { icon: 'bandeja-pausa', status: 'Colmena: en pausa por errores' }
        : { icon: 'bandeja-pausa', status: `Colmena: en pausa por horario. ${view.detail ?? ''}`.trim() },
    stopped: { icon: 'bandeja-frenada', status: `Detenida: ${brake && brake.status !== 'running' ? brake.motivo : 'freno activado'}` },
    error: { icon: 'bandeja-error', status: 'Colmena: la última vuelta falló' }
  }
  const { icon, status } = byTone[view.tone]
  return { icon, status: clip(status), canSyncNow: view.canSyncNow, brakeAction }
}

function clip(text: string): string {
  return text.length <= TOOLTIP_MAX ? text : `${text.slice(0, TOOLTIP_MAX - 1)}…`
}
