import type { Notifier } from '../core/notifications/notifier'
import type { NotificationStore } from '../core/notifications/store'
import { IpcChannel } from '../shared/api'
import type { Ipc } from './ipc'

export function registerNotificationsIpc(store: NotificationStore, notifier: Notifier, ipc: Ipc): void {
  ipc.handle(IpcChannel.notificationsList, () => store.list())
  ipc.handle(IpcChannel.notificationsUnread, () => store.unreadCount())
  ipc.handle(IpcChannel.notificationsMarkAllRead, async () => {
    await store.markAllRead()
    ipc.send(IpcChannel.notificationsChanged)
    return store.list()
  })
  notifier.onChange(() => ipc.send(IpcChannel.notificationsChanged))
}
