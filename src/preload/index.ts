import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron'
import { IpcChannel, type AppApi } from '../shared/api'
import type { AuthState } from '../shared/auth'
import type { BrakeState } from '../shared/brake'
import type { SyncState } from '../shared/sync'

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
  },
  sync: {
    getState: () => ipcRenderer.invoke(IpcChannel.syncGetState),
    now: () => ipcRenderer.invoke(IpcChannel.syncNow),
    onChange: (listener) => {
      const handler = (_event: IpcRendererEvent, state: SyncState): void => listener(state)
      ipcRenderer.on(IpcChannel.syncChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.syncChanged, handler)
    }
  },
  brake: {
    getState: () => ipcRenderer.invoke(IpcChannel.brakeGetState),
    stop: () => ipcRenderer.invoke(IpcChannel.brakeStop),
    resume: () => ipcRenderer.invoke(IpcChannel.brakeResume),
    onChange: (listener) => {
      const handler = (_event: IpcRendererEvent, state: BrakeState): void => listener(state)
      ipcRenderer.on(IpcChannel.brakeChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.brakeChanged, handler)
    }
  },
  panel: {
    get: () => ipcRenderer.invoke(IpcChannel.panelGet),
    onChange: (listener) => {
      const handler = (): void => listener()
      ipcRenderer.on(IpcChannel.panelChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.panelChanged, handler)
    }
  },
  reminders: {
    confirm: (id) => ipcRenderer.invoke(IpcChannel.reminderConfirm, id),
    discard: (id) => ipcRenderer.invoke(IpcChannel.reminderDiscard, id),
    acceptChange: (id) => ipcRenderer.invoke(IpcChannel.reminderAcceptChange, id),
    rejectChange: (id) => ipcRenderer.invoke(IpcChannel.reminderRejectChange, id)
  },
  miel: {
    open: (path) => ipcRenderer.invoke(IpcChannel.mielOpen, path)
  }
}

contextBridge.exposeInMainWorld('app', api)
