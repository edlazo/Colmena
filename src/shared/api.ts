import type { AuthState } from './auth'
import type { BrakeState } from './brake'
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
  miel: {
    /** Abre en el navegador una ruta de MIeL, por ejemplo la de un mensaje. */
    open(path: string): Promise<void>
  }
}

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
  mielOpen: 'miel:open'
} as const
