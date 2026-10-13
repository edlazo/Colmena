import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import type { AuthService } from '../core/auth/auth-service'
import { IpcChannel } from '../shared/api'

const MAX_FIELD_LENGTH = 256

export function registerIpc(auth: AuthService, getWindow: () => BrowserWindow | null): void {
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
  handle(IpcChannel.authSignOut, () => auth.signOut())
  handle(IpcChannel.authRetry, () => auth.resume())
  handle(IpcChannel.authSignIn, (usuario, clave) => {
    if (!isField(usuario) || !isField(clave)) throw new Error('Usuario o contraseña inválidos')
    return auth.signIn(usuario.trim(), clave)
  })

  auth.onChange((state) => {
    const win = getWindow()
    if (win && !win.isDestroyed()) win.webContents.send(IpcChannel.authChanged, state)
  })
}

function isField(value: unknown): value is string {
  return typeof value === 'string' && value.length > 0 && value.length <= MAX_FIELD_LENGTH
}
