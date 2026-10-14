import type { AuthState } from '../../shared/auth'
import { SyncStatus } from './SyncStatus'

type SessionState = Extract<AuthState, { status: 'signedIn' | 'offline' }>

export function SessionCard({ auth }: { auth: SessionState }) {
  const online = auth.status === 'signedIn'

  return (
    <section className="card">
      <h2>{online ? 'Sesión iniciada' : 'Sin conexión con MIeL'}</h2>
      <p>
        <span className={online ? 'dot dot-ok' : 'dot dot-warn'} aria-hidden="true" />
        {online ? 'Conectado a MIeL como ' : 'Cuenta guardada: '}
        <strong>{auth.usuario}</strong>
      </p>

      {!online && (
        <p className="notice notice-error" role="alert">
          {auth.detalle}
        </p>
      )}

      <SyncStatus />

      <div className="actions">
        {!online && (
          <button type="button" onClick={() => void window.app.auth.retry()}>
            Reintentar
          </button>
        )}
        <button type="button" className="secondary" onClick={() => void window.app.auth.signOut()}>
          {online ? 'Cerrar sesión' : 'Usar otra cuenta'}
        </button>
      </div>

      <p className="hint">Cerrar sesión borra de esta PC el usuario, la contraseña, la sesión guardada y los datos de la cuenta.</p>
    </section>
  )
}
