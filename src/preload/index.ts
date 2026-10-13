import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron'
import { IpcChannel, type AppApi } from '../shared/api'
import type { AuthState } from '../shared/auth'

const api: AppApi = {
  auth: {
    getState: () => ipcRenderer.invoke(IpcChannel.authGetState),
    signIn: (usuario, clave) => ipcRenderer.invoke(IpcChannel.authSignIn, usuario, clave),
    signOut: () => ipcRenderer.invoke(IpcChannel.authSignOut),
    retry: () => ipcRenderer.invoke(IpcChannel.authRetry),
    onChange: (listener) => {
      const handler = (_event: IpcRendererEvent, state: AuthState): void => listener(state)
      ipcRenderer.on(IpcChannel.authChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.authChanged, handler)
    }
  }
}

contextBridge.exposeInMainWorld('app', api)
