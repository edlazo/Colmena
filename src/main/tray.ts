import { app, Menu, nativeImage, Tray } from 'electron'
import { join } from 'node:path'
import type { Brake } from '../core/brake/brake'
import type { SyncLoop } from '../core/sync/sync-loop'
import { trayView } from './tray-view'

export interface TrayOptions {
  brake: Brake
  sync: SyncLoop
  showWindow: () => void
}

/**
 * Ícono junto al reloj, con "Detener todo" a mano aunque la ventana esté cerrada o trabada.
 * La primera línea del menú dice el estado, así no hace falta abrir la app para saberlo.
 */
export function createTray({ brake, sync, showWindow }: TrayOptions): Tray {
  const icon = (name: string) => nativeImage.createFromPath(join(app.getAppPath(), 'resources', `${name}.png`))
  const tray = new Tray(icon('bandeja'))
  tray.on('click', showWindow)

  const update = (): void => {
    const view = trayView(sync.getState(), brake.getState())
    tray.setImage(icon(view.icon))
    tray.setToolTip(view.status)
    tray.setContextMenu(
      Menu.buildFromTemplate([
        { label: view.status, enabled: false },
        { label: 'Abrir Colmena', click: showWindow },
        { label: 'Actualizar ahora', enabled: view.canSyncNow, click: () => void sync.syncNow() },
        { type: 'separator' },
        view.brakeAction === 'resume'
          ? { label: 'Reanudar', click: () => void brake.resume() }
          : { label: 'Detener todo', click: () => void brake.trip('Lo detuviste con "Detener todo".') },
        { type: 'separator' },
        { label: 'Salir', click: () => app.quit() }
      ])
    )
  }

  update()
  brake.onChange(update)
  sync.onChange(update)
  // Sin cambios de estado, la hora de la próxima vuelta y la pausa por horario igual cambian.
  setInterval(update, 60_000).unref()
  return tray
}
