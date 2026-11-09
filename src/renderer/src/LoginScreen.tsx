import { useState, type FormEvent } from 'react'
import type { AuthState } from '../../shared/auth'
import { BrakeBanner } from './BrakeBanner'
import { Icon, Logo } from './ui'

type LoginState = Exclude<AuthState, { status: 'signedIn' | 'offline' }>

/**
 * Primer inicio: usuario y contraseña de MIeL, sobre el degradado de marca. `onSignedIn` se llama si el
 * inicio de sesión que se escribió acá salió bien, para mostrar el recorrido.
 */
export function LoginScreen({ auth, onSignedIn }: { auth: LoginState; onSignedIn: () => void }) {
  const [usuario, setUsuario] = useState('usuario' in auth ? auth.usuario : '')
  const [clave, setClave] = useState('')
  const [ingreso, setIngreso] = useState(false)
  const [fallo, setFallo] = useState<string | null>(null)

  const busy = auth.status === 'signingIn'
  const aviso = fallo ?? mensaje(auth)

  async function submit(event: FormEvent) {
    event.preventDefault()
    setFallo(null)
    const enviada = clave
    // La contraseña no queda en la interfaz después de enviarla.
    setClave('')
    try {
      const state = await window.app.auth.signIn(usuario, enviada, ingreso ? 'ingreso' : 'miel')
      if (state.status === 'signedIn') onSignedIn()
    } catch {
      setFallo('No se pudo iniciar sesión. Probá de nuevo.')
    }
  }

  return (
    <main className="login">
      <form className="login-card" onSubmit={submit} aria-labelledby="login-titulo">
        <div className="login-brand">
          <Logo size={36} />
          Colmena
        </div>
        <h1 id="login-titulo">Ingresá con tu cuenta de MIeL</h1>

        <BrakeBanner />

        <div className="login-sitio">
          <button type="button" role="switch" aria-checked={ingreso} className="switch" disabled={busy} onClick={() => setIngreso(!ingreso)}>
            <span className="switch-track" aria-hidden="true" />
            MIeL Ingreso
          </button>
          <p className="hint">
            {ingreso ? 'Cuenta del curso de ingreso, en mielingreso.unlam.edu.ar.' : 'Cuenta de la carrera, en miel.unlam.edu.ar.'}
          </p>
        </div>

        <label className="field">
          Usuario
          <input
            className="input"
            name="usuario"
            autoComplete="off"
            autoFocus
            required
            disabled={busy}
            value={usuario}
            onChange={(e) => setUsuario(e.target.value)}
          />
        </label>

        <label className="field">
          Contraseña
          <input
            className="input"
            name="clave"
            type="password"
            autoComplete="off"
            required
            disabled={busy}
            value={clave}
            onChange={(e) => setClave(e.target.value)}
          />
        </label>

        {aviso && (
          <p className="notice notice-error" role="alert">
            <Icon name="error" />
            <span>{aviso}</span>
          </p>
        )}

        <button type="submit" className="btn btn-primary" disabled={busy || !usuario.trim() || !clave}>
          {busy ? 'Ingresando…' : 'Ingresar'}
        </button>

        <p className="notice notice-info">
          <Icon name="lock" />
          <span>Tus datos se guardan encriptados en esta PC y solo se envían a MIeL.</span>
        </p>
      </form>
    </main>
  )
}

function mensaje(auth: LoginState): string | null {
  switch (auth.status) {
    case 'rejected':
      return auth.manual
        ? 'MIeL rechazó el usuario o la contraseña. Revisá los datos antes de volver a intentar: varios intentos fallidos pueden bloquear tu cuenta.'
        : 'MIeL rechazó la contraseña guardada. Si la cambiaste en MIeL, tocá Reanudar arriba y escribila de nuevo.'
    case 'blocked':
      return 'MIeL informa que tu usuario está bloqueado. Tenés que resolverlo en MIeL antes de volver a entrar.'
    case 'signedOut':
      return auth.detalle ?? null
    case 'signingIn':
      return null
  }
}
