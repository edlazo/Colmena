import { useCallback, useEffect, useState } from 'react'
import { AccountView } from './AccountView'
import { BrakeBanner } from './BrakeBanner'
import { LoginScreen } from './LoginScreen'
import { MateriasView } from './MateriasView'
import { NotificationsView, useNotifications } from './NotificationsView'
import { PanelView } from './PanelView'
import { Sidebar, type NavItem } from './Sidebar'
import { ToastHost } from './Toasts'
import { Topbar } from './Topbar'
import { useAuthState } from './useAuthState'

type Section = 'panel' | 'materias' | 'notificaciones' | 'cuenta'

export function App() {
  const auth = useAuthState()
  const [section, setSection] = useState<Section>('panel')
  const notifications = useNotifications()
  const openNotifications = useCallback(() => setSection('notificaciones'), [])

  // Al tocar un aviso de Windows, la lógica pide ir a una pantalla.
  useEffect(() => window.app.notifications.onNavigate(setSection), [])

  if (auth === null) return null
  if (auth.status !== 'signedIn' && auth.status !== 'offline') return <LoginScreen auth={auth} />

  const sections: NavItem<Section>[] = [
    { id: 'panel', label: 'Panel', icon: 'space_dashboard' },
    { id: 'materias', label: 'Materias', icon: 'menu_book' },
    {
      id: 'notificaciones',
      label: 'Notificaciones',
      icon: 'notifications',
      badge: notifications.unread > 0 ? `${notifications.unread} sin leer` : null
    }
  ]

  return (
    <ToastHost onOpenNotifications={openNotifications}>
      <div className="app">
        <Sidebar items={sections} current={section} onNavigate={setSection} />
        <main className="content">
          <Topbar usuario={auth.usuario} accountOpen={section === 'cuenta'} onAccount={() => setSection('cuenta')} />
          <div className="content-inner">
            <BrakeBanner />
            {section === 'panel' && <PanelView />}
            {section === 'materias' && <MateriasView />}
            {section === 'notificaciones' && <NotificationsView list={notifications.list} setList={notifications.setList} />}
            {section === 'cuenta' && <AccountView auth={auth} />}
          </div>
        </main>
      </div>
    </ToastHost>
  )
}
