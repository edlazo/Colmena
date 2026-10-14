import { app, Menu, nativeImage, Tray } from 'electron'
import { join } from 'node:path'
import type { Brake } from '../core/brake/brake'
import type { BrakeState } from '../shared/brake'

export interface TrayOptions {
  brake: Brake
  showWindow: () => void
}

/** Ícono junto al reloj, con "Detener todo" a mano aunque la ventana esté cerrada o trabada. */
export function createTray({ brake, showWindow }: TrayOptions): Tray {
  const icon = (name: string) => nativeImage.createFromPath(join(app.getAppPath(), 'resources', `${name}.png`))
  const tray = new Tray(icon('bandeja'))
  tray.on('click', showWindow)

  const update = (state: BrakeState): void => {
    const stopped = state.status !== 'running'
    tray.setImage(icon(stopped ? 'bandeja-frenada' : 'bandeja'))
    tray.setToolTip(stopped ? `${app.getName()}: detenido. ${state.motivo}` : app.getName())

    // Reanudar solo tiene sentido si el freno espera al usuario. Mientras se vaya a
    // levantar solo (pausa por errores, límite diario), se puede detener del todo.
    const waitsForUser = state.status === 'stopped' && state.until === null
    tray.setContextMenu(
      Menu.buildFromTemplate([
        { label: `Abrir ${app.getName()}`, click: showWindow },
        { type: 'separator' },
        waitsForUser
          ? { label: 'Reanudar', click: () => void brake.resume() }
          : { label: 'Detener todo', click: () => void brake.trip('Lo detuviste con "Detener todo".') },
        { type: 'separator' },
        { label: 'Salir', click: () => app.quit() }
      ])
    )
  }

  update(brake.getState())
  brake.onChange(update)
  return tray
}
