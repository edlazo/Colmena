import { shell } from 'electron'
import type { CalendarService } from '../core/calendar/calendar-service'
import { IpcChannel } from '../shared/api'
import type { Ipc } from './ipc'

/** Google Calendar desde Cuenta. Ningún pedido trae datos de la ventana: no hay nada que validar. */
export function registerCalendarIpc(calendar: CalendarService, ipc: Ipc): void {
  ipc.handle(IpcChannel.calendarGetState, () => calendar.getState())
  ipc.handle(IpcChannel.calendarConnect, () => calendar.connect())
  ipc.handle(IpcChannel.calendarCancel, () => calendar.cancel())
  ipc.handle(IpcChannel.calendarDisconnect, () => calendar.disconnect())
  ipc.handle(IpcChannel.calendarDismiss, () => calendar.dismiss())
  ipc.handle(IpcChannel.calendarOpenGoogle, () => shell.openExternal('https://calendar.google.com/calendar/r/settings'))
  calendar.onChange((state) => ipc.send(IpcChannel.calendarChanged, state))
}
