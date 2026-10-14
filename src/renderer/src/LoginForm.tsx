import { useState, type FormEvent } from 'react'
import type { AuthState } from '../../shared/auth'

type LoginState = Exclude<AuthState, { status: 'signedIn' | 'offline' }>

export function LoginForm({ auth }: { auth: LoginState }) {
  const [usuario, setUsuario] = useState('usuario' in auth ? auth.usuario : '')
  const [clave, setClave] = useState('')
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
      await window.app.auth.signIn(usuario, enviada)
    } catch {
      setFallo('No se pudo iniciar sesión. Probá de nuevo.')
    }
  }

  return (
    <form className="card" onSubmit={submit}>
      <h2>Ingresá con tu cuenta de MIeL</h2>

      <label>
        Usuario
        <input
          name="usuario"
          autoComplete="off"
          autoFocus
          required
          disabled={busy}
          value={usuario}
          onChange={(e) => setUsuario(e.target.value)}
        />
      </label>

      <label>
        Contraseña
        <input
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
          {aviso}
        </p>
      )}

      <button type="submit" disabled={busy || !usuario.trim() || !clave}>
        {busy ? 'Ingresando…' : 'Ingresar'}
      </button>

      <p className="hint">Tus datos se guardan encriptados en esta PC y solo se envían a MIeL.</p>
    </form>
  )
}

function mensaje(auth: LoginState): string | null {
  switch (auth.status) {
    case 'rejected':
      return auth.manual
        ? 'MIeL rechazó el usuario o la contraseña. Revisá los datos antes de volver a intentar: varios intentos fallidos pueden bloquear tu cuenta.'
        : 'MIeL rechazó la contraseña guardada. Si la cambiaste en MIeL, escribila de nuevo.'
    case 'blocked':
      return 'MIeL informa que tu usuario está bloqueado. Tenés que resolverlo en MIeL antes de volver a entrar.'
    case 'signedOut':
      return auth.detalle ?? null
    case 'signingIn':
      return null
  }
}
