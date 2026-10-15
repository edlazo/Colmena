import type { AuthState } from './auth'
import type { BrakeState } from './brake'
import type { MateriaDetalle, MateriaResumen } from './materias'
import type { AppNotification, AppSection, Toast } from './notifications'
import type { PanelData } from './panel'
import type { SyncState } from './sync'

/** Lo único que la interfaz puede pedirle a la lógica. Se expone como `window.app`. */
export interface AppApi {
  auth: {
    getState(): Promise<AuthState>
    signIn(usuario: string, clave: string): Promise<AuthState>
    signOut(): Promise<AuthState>
    /** Reintenta con las credenciales guardadas cuando el estado es `offline`. */
    retry(): Promise<AuthState>
    /** Devuelve la función para dejar de escuchar. */
    onChange(listener: (state: AuthState) => void): () => void
  }
  sync: {
    getState(): Promise<SyncState>
    /** Sincroniza en el momento, a cualquier hora. */
    now(): Promise<SyncState>
    onChange(listener: (state: SyncState) => void): () => void
  }
  brake: {
    getState(): Promise<BrakeState>
    /** "Detener todo": corta las peticiones en curso y no deja salir ninguna más. */
    stop(): Promise<BrakeState>
    /** "Reanudar": vuelve a dejar salir peticiones. */
    resume(): Promise<BrakeState>
    onChange(listener: (state: BrakeState) => void): () => void
  }
  panel: {
    get(): Promise<PanelData>
    /** Avisa que cambiaron los datos (terminó una vuelta, se confirmó algo): hay que volver a pedirlos. */
    onChange(listener: () => void): () => void
  }
  /** Lo que se puede hacer con un recordatorio desde el panel. Cada acción devuelve el panel nuevo. */
  reminders: {
    confirm(id: number): Promise<PanelData>
    discard(id: number): Promise<PanelData>
    acceptChange(id: number): Promise<PanelData>
    rejectChange(id: number): Promise<PanelData>
  }
  materias: {
    list(): Promise<MateriaResumen[]>
    /** Todo lo que la app guardó de una materia; `null` si ya no está en MIeL. */
    get(id: string): Promise<MateriaDetalle | null>
    /** Sigue o deja de seguir una materia. Devuelve la lista nueva. */
    follow(id: string, seguida: boolean): Promise<MateriaResumen[]>
    /** Avisa que cambiaron los datos (terminó una vuelta): hay que volver a pedirlos. */
    onChange(listener: () => void): () => void
  }
  /** El modo de la interfaz. Se guarda en esta PC y se aplica al abrir la app. */
  theme: {
    get(): Promise<Theme>
    set(theme: Theme): Promise<Theme>
  }
  miel: {
    /** Abre en el navegador una ruta de MIeL, por ejemplo la de un mensaje. */
    open(path: string): Promise<void>
  }
  notifications: {
    /** El historial, lo más reciente primero. */
    list(): Promise<AppNotification[]>
    unread(): Promise<number>
    /** Marca todo como leído y devuelve el historial. */
    markAllRead(): Promise<AppNotification[]>
    /** Avisa que cambió el historial. */
    onChange(listener: () => void): () => void
    /** Una novedad para mostrar como aviso en la app. */
    onToast(listener: (toast: Toast) => void): () => void
    /** Ir a una pantalla, por ejemplo después de tocar un aviso de Windows. */
    onNavigate(listener: (section: AppSection) => void): () => void
  }
}

/** `system` sigue el modo elegido en Windows. */
export type Theme = 'system' | 'light' | 'dark'

export const isTheme = (value: unknown): value is Theme => value === 'system' || value === 'light' || value === 'dark'

export const IpcChannel = {
  authGetState: 'auth:getState',
  authSignIn: 'auth:signIn',
  authSignOut: 'auth:signOut',
  authRetry: 'auth:retry',
  authChanged: 'auth:changed',
  syncGetState: 'sync:getState',
  syncNow: 'sync:now',
  syncChanged: 'sync:changed',
  brakeGetState: 'brake:getState',
  brakeStop: 'brake:stop',
  brakeResume: 'brake:resume',
  brakeChanged: 'brake:changed',
  panelGet: 'panel:get',
  panelChanged: 'panel:changed',
  reminderConfirm: 'reminder:confirm',
  reminderDiscard: 'reminder:discard',
  reminderAcceptChange: 'reminder:acceptChange',
  reminderRejectChange: 'reminder:rejectChange',
  materiasList: 'materias:list',
  materiasGet: 'materias:get',
  materiasFollow: 'materias:follow',
  materiasChanged: 'materias:changed',
  themeGet: 'theme:get',
  themeSet: 'theme:set',
  mielOpen: 'miel:open',
  notificationsList: 'notifications:list',
  notificationsUnread: 'notifications:unread',
  notificationsMarkAllRead: 'notifications:markAllRead',
  notificationsChanged: 'notifications:changed',
  notificationsToast: 'notifications:toast',
  appNavigate: 'app:navigate'
} as const
