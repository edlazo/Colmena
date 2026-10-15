import { useEffect, useState } from 'react'
import type { Theme } from '../../shared/api'
import type { AuthState } from '../../shared/auth'
import { Icon } from './ui'

const THEMES: { id: Theme; label: string; icon: string }[] = [
  { id: 'light', label: 'Claro', icon: 'light_mode' },
  { id: 'dark', label: 'Oscuro', icon: 'dark_mode' },
  { id: 'system', label: 'Como Windows', icon: 'contrast' }
]

type SessionState = Extract<AuthState, { status: 'signedIn' | 'offline' }>

/** La cuenta de MIeL: con qué usuario está conectada la app, cerrar sesión y el modo claro u oscuro. */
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

      <ThemePicker />
    </>
  )
}

function ThemePicker() {
  const [theme, setTheme] = useState<Theme | null>(null)
  useEffect(() => void window.app.theme.get().then(setTheme), [])

  const pick = (next: Theme) => {
    setTheme(next)
    void window.app.theme.set(next)
  }

  return (
    <section className="panel account-card" aria-labelledby="apariencia">
      <h2 id="apariencia" className="section-title">
        Apariencia
      </h2>
      <fieldset className="segmented">
        <legend className="sr-only">Modo de la app</legend>
        {THEMES.map((t) => (
          <label key={t.id} className="segment">
            <input type="radio" name="tema" value={t.id} checked={theme === t.id} onChange={() => pick(t.id)} />
            <Icon name={t.icon} size={18} />
            {t.label}
          </label>
        ))}
      </fieldset>
      <p className="hint">Como Windows usa el modo claro u oscuro que tengas elegido en Windows.</p>
    </section>
  )
}
