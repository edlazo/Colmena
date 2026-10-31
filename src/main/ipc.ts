import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import type { AuthService } from '../core/auth/auth-service'
import type { Brake } from '../core/brake/brake'
import type { SyncLoop } from '../core/sync/sync-loop'
import { IpcChannel } from '../shared/api'

const MAX_FIELD_LENGTH = 256

export interface Ipc {
  /** Atiende un pedido de la interfaz. Solo la ventana de la app puede pedirle cosas a la lógica. */
  handle(channel: string, handler: (...args: unknown[]) => unknown): void
  /** Le avisa algo a la interfaz, si la ventana está abierta. */
  send(channel: string, value?: unknown): void
}

/** Un número de comisión o de práctica de MIeL, tal como llega de la ventana. */
export const isMielId = (value: unknown): value is string => typeof value === 'string' && /^\d{1,12}$/.test(value)

export function createIpc(getWindow: () => BrowserWindow | null): Ipc {
  return {
    handle(channel, handler) {
      ipcMain.handle(channel, (event: IpcMainInvokeEvent, ...args: unknown[]) => {
        const win = getWindow()
        if (!win || event.senderFrame !== win.webContents.mainFrame) {
          throw new Error('Origen no autorizado')
        }
        return handler(...args)
      })
    },
    send(channel, value) {
      const win = getWindow()
      if (win && !win.isDestroyed()) win.webContents.send(channel, value)
    }
  }
}

export function registerIpc(auth: AuthService, sync: SyncLoop, brake: Brake, ipc: Ipc): void {
  const { handle, send } = ipc

  handle(IpcChannel.authGetState, () => auth.getState())
  handle(IpcChannel.authSignOut, async () => {
    // Se corta la sincronización y se espera la vuelta en curso antes de borrar los datos de la cuenta.
    await sync.stop()
    return auth.signOut()
  })
  handle(IpcChannel.authRetry, () => auth.resume())
  handle(IpcChannel.authSignIn, (usuario, clave, sitio) => {
    if (!isField(usuario) || !isField(clave)) throw new Error('Usuario o contraseña inválidos')
    if (sitio !== 'miel' && sitio !== 'ingreso') throw new Error('MIeL inválido')
    return auth.signIn(usuario.trim(), clave, sitio)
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

  auth.onChange((state) => send(IpcChannel.authChanged, state))
  sync.onChange((state) => send(IpcChannel.syncChanged, state))
  brake.onChange((state) => send(IpcChannel.brakeChanged, state))
}

function isField(value: unknown): value is string {
  return typeof value === 'string' && value.length > 0 && value.length <= MAX_FIELD_LENGTH
}
