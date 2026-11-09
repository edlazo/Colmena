import { useCallback, useEffect, useRef, useState } from 'react'
import { AccountView } from './AccountView'
import { BrakeBanner } from './BrakeBanner'
import { LoginScreen } from './LoginScreen'
import { MateriasView } from './MateriasView'
import { MaterialView } from './MaterialView'
import { NotificationsView, useNotifications } from './NotificationsView'
import { PanelView } from './PanelView'
import { RemindersView, useReminders } from './RemindersView'
import { markTourSeen, startTour, stopTour, tourSeen } from './tour'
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
  // El recorrido se pide al iniciar sesión desde la pantalla de entrada, si nunca se vio en esta PC,
  // o desde Cuenta; arranca cuando la ventana principal ya está a la vista, sobre el panel.
  const [tour, setTour] = useState(false)
  const signedIn = auth?.status === 'signedIn' || auth?.status === 'offline'
  useEffect(() => {
    if (!tour || !signedIn) return
    setTour(false)
    setSection('panel')
    startTour()
  }, [tour, signedIn])
  // Quien abre Colmena con la sesión ya iniciada la venía usando: no le toca el recorrido al volver a entrar.
  const sawLogin = useRef(false)
  useEffect(() => {
    if (auth && !signedIn) sawLogin.current = true
    if (signedIn && !sawLogin.current) markTourSeen()
    if (!signedIn) stopTour()
  }, [auth, signedIn])

  // Al tocar un aviso de Windows, la lógica pide ir a una pantalla.
  useEffect(() => window.app.notifications.onNavigate(setSection), [])

  if (auth === null) return null
  if (auth.status !== 'signedIn' && auth.status !== 'offline') return <LoginScreen auth={auth} onSignedIn={() => setTour(!tourSeen())} />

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
            {section === 'cuenta' && <AccountView auth={auth} onTour={() => setTour(true)} />}
          </div>
        </main>
      </div>
    </ToastHost>
  )
}
