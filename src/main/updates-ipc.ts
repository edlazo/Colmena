import { IpcChannel } from '../shared/api'
import type { Ipc } from './ipc'
import type { UpdateService } from './updates'

export function registerUpdatesIpc(updates: UpdateService, ipc: Ipc): void {
  ipc.handle(IpcChannel.updatesGetState, () => updates.getState())
  ipc.handle(IpcChannel.updatesCheck, () => updates.check())
  ipc.handle(IpcChannel.updatesInstall, () => updates.install())
  updates.onChange((state) => ipc.send(IpcChannel.updatesChanged, state))
}
