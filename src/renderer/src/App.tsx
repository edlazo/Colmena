import { BrakeBanner } from './BrakeBanner'
import { LoginForm } from './LoginForm'
import { SessionCard } from './SessionCard'
import { useAuthState } from './useAuthState'

export function App() {
  const auth = useAuthState()

  return (
    <main className="shell">
      <header className="brand">
        <span className="brand-mark" aria-hidden="true" />
        <h1>Notificador Universitario</h1>
      </header>
      <BrakeBanner />
      {auth === null ? null : auth.status === 'signedIn' || auth.status === 'offline' ? (
        <SessionCard auth={auth} />
      ) : (
        <LoginForm auth={auth} />
      )}
    </main>
  )
}
