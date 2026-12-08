import { contextBridge, ipcRenderer, webUtils, type IpcRendererEvent } from 'electron'
import type { CalendarState } from '../shared/calendar'
import { IpcChannel, type AppApi } from '../shared/api'
import type { AuthState } from '../shared/auth'
import type { BrakeState } from '../shared/brake'
import type { AppSection, Toast } from '../shared/notifications'
import type { SyncState } from '../shared/sync'
import type { UpdateState } from '../shared/updates'

const SOLO_EN_RUST = 'Escribir mensajes solo está en Colmena (Rust)'

const api: AppApi = {
  auth: {
    getState: () => ipcRenderer.invoke(IpcChannel.authGetState),
    signIn: (usuario, clave, sitio) => ipcRenderer.invoke(IpcChannel.authSignIn, usuario, clave, sitio),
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
    list: () => ipcRenderer.invoke(IpcChannel.reminderList),
    markDelivered: (id) => ipcRenderer.invoke(IpcChannel.reminderMarkDelivered, id),
    restore: (id) => ipcRenderer.invoke(IpcChannel.reminderRestore, id),
    edit: (id, datos) => ipcRenderer.invoke(IpcChannel.reminderEdit, id, datos),
    create: (datos) => ipcRenderer.invoke(IpcChannel.reminderCreate, datos),
    confirm: (id) => ipcRenderer.invoke(IpcChannel.reminderConfirm, id),
    discard: (id) => ipcRenderer.invoke(IpcChannel.reminderDiscard, id),
    acceptChange: (id) => ipcRenderer.invoke(IpcChannel.reminderAcceptChange, id),
    rejectChange: (id) => ipcRenderer.invoke(IpcChannel.reminderRejectChange, id)
  },
  materias: {
    list: () => ipcRenderer.invoke(IpcChannel.materiasList),
    get: (id) => ipcRenderer.invoke(IpcChannel.materiasGet, id),
    follow: (id, seguida) => ipcRenderer.invoke(IpcChannel.materiasFollow, id, seguida),
    onChange: (listener) => {
      const handler = (): void => listener()
      ipcRenderer.on(IpcChannel.materiasChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.materiasChanged, handler)
    }
  },
  material: {
    get: (comisionId) => ipcRenderer.invoke(IpcChannel.materialGet, comisionId),
    search: (busqueda) => ipcRenderer.invoke(IpcChannel.materialSearch, busqueda),
    progress: () => ipcRenderer.invoke(IpcChannel.materialProgress),
    open: (comisionId, id) => ipcRenderer.invoke(IpcChannel.materialOpen, comisionId, id),
    openOutside: (comisionId, id) => ipcRenderer.invoke(IpcChannel.materialOpenOutside, comisionId, id),
    showInFolder: (comisionId, id) => ipcRenderer.invoke(IpcChannel.materialShowInFolder, comisionId, id),
    showFolder: (comisionId) => ipcRenderer.invoke(IpcChannel.materialShowFolder, comisionId),
    downloadNow: (comisionId, id) => ipcRenderer.invoke(IpcChannel.materialDownloadNow, comisionId, id),
    onChange: (listener) => {
      const handler = (): void => listener()
      ipcRenderer.on(IpcChannel.materialChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.materialChanged, handler)
    }
  },
  calendar: {
    getState: () => ipcRenderer.invoke(IpcChannel.calendarGetState),
    connect: () => ipcRenderer.invoke(IpcChannel.calendarConnect),
    cancel: () => ipcRenderer.invoke(IpcChannel.calendarCancel),
    disconnect: () => ipcRenderer.invoke(IpcChannel.calendarDisconnect),
    dismiss: () => ipcRenderer.invoke(IpcChannel.calendarDismiss),
    openGoogle: () => ipcRenderer.invoke(IpcChannel.calendarOpenGoogle),
    onChange: (listener) => {
      const handler = (_event: IpcRendererEvent, state: CalendarState): void => listener(state)
      ipcRenderer.on(IpcChannel.calendarChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.calendarChanged, handler)
    }
  },
  entregas: {
    form: (comisionId, practicaId) => ipcRenderer.invoke(IpcChannel.entregasForm, comisionId, practicaId),
    // La ventana no ve rutas de archivos: el puente la saca del archivo elegido o soltado.
    send: (pedido, archivo, envio) => ipcRenderer.invoke(IpcChannel.entregasSend, pedido, webUtils.getPathForFile(archivo), envio),
    countdown: (on) => ipcRenderer.invoke(IpcChannel.entregasCountdown, on),
    getSimulation: () => ipcRenderer.invoke(IpcChannel.entregasGetSimulation),
    setSimulation: (on) => ipcRenderer.invoke(IpcChannel.entregasSetSimulation, on),
    onWindowAway: (listener) => {
      const handler = (): void => listener()
      ipcRenderer.on(IpcChannel.entregasWindowAway, handler)
      return () => ipcRenderer.removeListener(IpcChannel.entregasWindowAway, handler)
    }
  },
  // Escribir mensajes llegó después de la última versión de Electron: solo está en Colmena (Rust).
  mensajes: {
    teachers: () => Promise.reject(new Error(SOLO_EN_RUST)),
    reply: () => Promise.reject(new Error(SOLO_EN_RUST)),
    compose: () => Promise.reject(new Error(SOLO_EN_RUST))
  },
  theme: {
    set: (theme) => ipcRenderer.invoke(IpcChannel.themeSet, theme)
  },
  updates: {
    getState: () => ipcRenderer.invoke(IpcChannel.updatesGetState),
    check: () => ipcRenderer.invoke(IpcChannel.updatesCheck),
    install: () => ipcRenderer.invoke(IpcChannel.updatesInstall),
    onChange: (listener) => {
      const handler = (_event: IpcRendererEvent, state: UpdateState): void => listener(state)
      ipcRenderer.on(IpcChannel.updatesChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.updatesChanged, handler)
    }
  },
  miel: {
    open: (path) => ipcRenderer.invoke(IpcChannel.mielOpen, path)
  },
  notifications: {
    list: () => ipcRenderer.invoke(IpcChannel.notificationsList),
    unread: () => ipcRenderer.invoke(IpcChannel.notificationsUnread),
    markAllRead: () => ipcRenderer.invoke(IpcChannel.notificationsMarkAllRead),
    onChange: (listener) => {
      const handler = (): void => listener()
      ipcRenderer.on(IpcChannel.notificationsChanged, handler)
      return () => ipcRenderer.removeListener(IpcChannel.notificationsChanged, handler)
    },
    onToast: (listener) => {
      const handler = (_event: IpcRendererEvent, toast: Toast): void => listener(toast)
      ipcRenderer.on(IpcChannel.notificationsToast, handler)
      return () => ipcRenderer.removeListener(IpcChannel.notificationsToast, handler)
    },
    onNavigate: (listener) => {
      const handler = (_event: IpcRendererEvent, section: AppSection): void => listener(section)
      ipcRenderer.on(IpcChannel.appNavigate, handler)
      return () => ipcRenderer.removeListener(IpcChannel.appNavigate, handler)
    }
  }
}

contextBridge.exposeInMainWorld('app', api)
