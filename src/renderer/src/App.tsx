import { useState } from 'react'
import { AccountView } from './AccountView'
import { BrakeBanner } from './BrakeBanner'
import { LoginScreen } from './LoginScreen'
import { PanelView } from './PanelView'
import { Sidebar, type NavItem } from './Sidebar'
import { useAuthState } from './useAuthState'

type Section = 'panel' | 'cuenta'

const SECTIONS: NavItem<Section>[] = [{ id: 'panel', label: 'Panel', icon: 'space_dashboard' }]

export function App() {
  const auth = useAuthState()
  const [section, setSection] = useState<Section>('panel')

  if (auth === null) return null
  if (auth.status !== 'signedIn' && auth.status !== 'offline') return <LoginScreen auth={auth} />

  return (
    <div className="app">
      <Sidebar items={SECTIONS} current={section} onNavigate={setSection} usuario={auth.usuario} accountId="cuenta" />
      <main className="content">
        <div className="content-inner">
          <BrakeBanner />
          {section === 'panel' && <PanelView />}
          {section === 'cuenta' && <AccountView auth={auth} />}
        </div>
      </main>
    </div>
  )
}
