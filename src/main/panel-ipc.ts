import { shell } from 'electron'
import { isMielPath } from '../core/miel/links'
import type { PanelService } from '../core/panel/panel-service'
import { IpcChannel } from '../shared/api'
import type { Ipc } from './ipc'

export function registerPanelIpc(panel: PanelService, mielUrl: () => string, ipc: Ipc): void {
  const id = (value: unknown): number => {
    if (typeof value !== 'number' || !Number.isInteger(value) || value <= 0) throw new Error('Recordatorio inválido')
    return value
  }

  ipc.handle(IpcChannel.panelGet, () => panel.get())
  ipc.handle(IpcChannel.reminderConfirm, (value) => panel.confirm(id(value)))
  ipc.handle(IpcChannel.reminderDiscard, (value) => panel.discard(id(value)))
  ipc.handle(IpcChannel.reminderAcceptChange, (value) => panel.acceptChange(id(value)))
  ipc.handle(IpcChannel.reminderRejectChange, (value) => panel.rejectChange(id(value)))

  // Los enlaces del panel se abren en el navegador, siempre dentro de MIeL.
  ipc.handle(IpcChannel.mielOpen, async (value) => {
    if (!isMielPath(value)) throw new Error('Enlace inválido')
    await shell.openExternal(`${mielUrl()}${value}`)
  })

  panel.onChange(() => ipc.send(IpcChannel.panelChanged))
}
