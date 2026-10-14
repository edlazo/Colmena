import type { AuthState } from '../../shared/auth'
import { Icon } from './ui'

type SessionState = Extract<AuthState, { status: 'signedIn' | 'offline' }>

/** La cuenta de MIeL: con qué usuario está conectada la app, y cerrar sesión. */
export function AccountView({ auth }: { auth: SessionState }) {
  const online = auth.status === 'signedIn'

  return (
    <>
      <header className="page-head">
        <div>
          <h1 className="page-title">Cuenta</h1>
          <p className="page-sub">{online ? 'Conectada a MIeL.' : 'Sin conexión con MIeL.'}</p>
        </div>
      </header>

      <section className="panel account-card" aria-label="Cuenta de MIeL">
        <p>
          {online ? 'Conectado a MIeL como ' : 'Cuenta guardada: '}
          <strong>{auth.usuario}</strong>
        </p>

        {!online && (
          <p className="notice notice-error" role="alert">
            <Icon name="cloud_off" />
            <span>{auth.detalle}</span>
          </p>
        )}

        <div className="actions">
          {!online && (
            <button type="button" className="btn btn-primary" onClick={() => void window.app.auth.retry()}>
              Reintentar
            </button>
          )}
          <button type="button" className="btn btn-secondary" onClick={() => void window.app.auth.signOut()}>
            <Icon name="logout" />
            {online ? 'Cerrar sesión' : 'Usar otra cuenta'}
          </button>
        </div>

        <p className="hint">
          Cerrar sesión borra de esta PC el usuario, la contraseña, la sesión guardada y los datos de la cuenta.
        </p>
      </section>
    </>
  )
}
