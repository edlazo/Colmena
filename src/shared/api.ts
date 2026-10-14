import type { AuthState } from './auth'
import type { BrakeState } from './brake'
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
  brakeChanged: 'brake:changed'
} as const
