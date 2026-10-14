import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import type { AuthService } from '../core/auth/auth-service'
import type { Brake } from '../core/brake/brake'
import type { SyncLoop } from '../core/sync/sync-loop'
import { IpcChannel } from '../shared/api'

const MAX_FIELD_LENGTH = 256

export function registerIpc(
  auth: AuthService,
  sync: SyncLoop,
  brake: Brake,
  getWindow: () => BrowserWindow | null
): void {
  // Solo la ventana de la app puede pedirle cosas a la lógica.
  const handle = (channel: string, handler: (...args: unknown[]) => unknown): void => {
    ipcMain.handle(channel, (event: IpcMainInvokeEvent, ...args: unknown[]) => {
      const win = getWindow()
      if (!win || event.senderFrame !== win.webContents.mainFrame) {
        throw new Error('Origen no autorizado')
      }
      return handler(...args)
    })
  }

  handle(IpcChannel.authGetState, () => auth.getState())
  handle(IpcChannel.authSignOut, async () => {
    // Se corta la sincronización y se espera la vuelta en curso antes de borrar los datos de la cuenta.
    await sync.stop()
    return auth.signOut()
  })
  handle(IpcChannel.authRetry, () => auth.resume())
  handle(IpcChannel.authSignIn, (usuario, clave) => {
    if (!isField(usuario) || !isField(clave)) throw new Error('Usuario o contraseña inválidos')
    return auth.signIn(usuario.trim(), clave)
  })

  handle(IpcChannel.syncGetState, () => sync.getState())
  handle(IpcChannel.syncNow, () => sync.syncNow())

  handle(IpcChannel.brakeGetState, () => brake.getState())
  handle(IpcChannel.brakeStop, async () => {
    await brake.trip('Lo detuviste con "Detener todo".')
    return brake.getState()
  })
  handle(IpcChannel.brakeResume, async () => {
    await brake.resume()
    return brake.getState()
  })

  const send = (channel: string, state: unknown): void => {
    const win = getWindow()
    if (win && !win.isDestroyed()) win.webContents.send(channel, state)
  }
  auth.onChange((state) => send(IpcChannel.authChanged, state))
  sync.onChange((state) => send(IpcChannel.syncChanged, state))
  brake.onChange((state) => send(IpcChannel.brakeChanged, state))
}

function isField(value: unknown): value is string {
  return typeof value === 'string' && value.length > 0 && value.length <= MAX_FIELD_LENGTH
}
