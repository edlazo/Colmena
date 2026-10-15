import { useEffect, useState } from 'react'
import { initials } from './Sidebar'
import { Icon } from './ui'
import { useBrakeState } from './useBrakeState'
import { useSyncState } from './useSyncState'
import { syncView } from './view/syncView'

const DARK = '(prefers-color-scheme: dark)'

/** Barra de arriba: "Actualizar ahora", "Detener todo", el modo claro u oscuro y la cuenta. */
export function Topbar({ usuario, accountOpen, onAccount }: { usuario: string; accountOpen: boolean; onAccount: () => void }) {
  const view = syncView(useSyncState(), useBrakeState())
  const dark = useDark()

  return (
    <header className="topbar">
      {view && (
        <button type="button" className="btn btn-ghost topbar-btn" disabled={!view.canSyncNow} onClick={() => void window.app.sync.now()}>
          <Icon name="sync" />
          Actualizar ahora
        </button>
      )}
      {view?.canStop && (
        <button type="button" className="btn btn-outline" onClick={() => void window.app.brake.stop()}>
          <Icon name="pan_tool" />
          Detener todo
        </button>
      )}
      <button
        type="button"
        className="btn btn-ghost topbar-btn"
        aria-label={dark ? 'Cambiar a modo claro' : 'Cambiar a modo oscuro'}
        onClick={() => void window.app.theme.set(dark ? 'light' : 'dark')}
      >
        <Icon name={dark ? 'light_mode' : 'dark_mode'} />
        {dark ? 'Claro' : 'Oscuro'}
      </button>
      <button
        type="button"
        className="avatar"
        aria-label={`Cuenta de MIeL: ${usuario}`}
        aria-current={accountOpen ? 'page' : undefined}
        onClick={onAccount}
      >
        {initials(usuario)}
      </button>
    </header>
  )
}

/** Si la app se ve en modo oscuro. Sigue lo que se elija acá y, si no se eligió nada, el modo de Windows. */
function useDark(): boolean {
  const [dark, setDark] = useState(() => matchMedia(DARK).matches)
  useEffect(() => {
    const media = matchMedia(DARK)
    const update = () => setDark(media.matches)
    media.addEventListener('change', update)
    return () => media.removeEventListener('change', update)
  }, [])
  return dark
}
