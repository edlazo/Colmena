import { useCallback, useEffect, useState } from 'react'
import { AccountView } from './AccountView'
import { BrakeBanner } from './BrakeBanner'
import { LoginScreen } from './LoginScreen'
import { MateriasView } from './MateriasView'
import { MaterialView } from './MaterialView'
import { NotificationsView, useNotifications } from './NotificationsView'
import { PanelView } from './PanelView'
import { RemindersView, useReminders } from './RemindersView'
import { Sidebar, type NavItem } from './Sidebar'
import { ToastHost } from './Toasts'
import { Topbar } from './Topbar'
import { useAuthState } from './useAuthState'
import { accountName } from './view/account'

type Section = 'panel' | 'materias' | 'material' | 'recordatorios' | 'notificaciones' | 'cuenta'

export function App() {
  const auth = useAuthState()
  const [section, setSection] = useState<Section>('panel')
  const notifications = useNotifications()
  const reminders = useReminders()
  const openNotifications = useCallback(() => setSection('notificaciones'), [])

  // Al tocar un aviso de Windows, la lógica pide ir a una pantalla.
  useEffect(() => window.app.notifications.onNavigate(setSection), [])

  if (auth === null) return null
  if (auth.status !== 'signedIn' && auth.status !== 'offline') return <LoginScreen auth={auth} />

  const pending = reminders.filter((r) => r.estado === 'por_verificar').length
  const sections: NavItem<Section>[] = [
    { id: 'panel', label: 'Panel', icon: 'space_dashboard' },
    { id: 'materias', label: 'Materias', icon: 'menu_book' },
    { id: 'material', label: 'Material', icon: 'library_books' },
    { id: 'recordatorios', label: 'Recordatorios', icon: 'alarm', badge: { count: pending, label: 'por verificar' } },
    { id: 'notificaciones', label: 'Notificaciones', icon: 'notifications', badge: { count: notifications.unread, label: 'sin leer' } }
  ]

  return (
    <ToastHost onOpenNotifications={openNotifications}>
      <div className="app">
        <Sidebar items={sections} current={section} onNavigate={setSection} />
        <main className="content">
          <Topbar cuenta={accountName(auth)} accountOpen={section === 'cuenta'} onAccount={() => setSection('cuenta')} />
          <div className="content-inner">
            <BrakeBanner />
            {section === 'panel' && <PanelView />}
            {section === 'materias' && <MateriasView />}
            {section === 'material' && <MaterialView />}
            {section === 'recordatorios' && <RemindersView list={reminders} />}
            {section === 'notificaciones' && <NotificationsView list={notifications.list} setList={notifications.setList} />}
            {section === 'cuenta' && <AccountView auth={auth} />}
          </div>
        </main>
      </div>
    </ToastHost>
  )
}
