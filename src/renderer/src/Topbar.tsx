import { useEffect, useState } from 'react'
import { initials } from './view/account'
import { Icon } from './ui'
import { useBrakeState } from './useBrakeState'
import { useSyncState } from './useSyncState'
import { useUpdates } from './useUpdates'
import { syncView } from './view/syncView'

const DARK = '(prefers-color-scheme: dark)'

/**
 * Barra de arriba: "Actualizar" cuando hay una versión nueva lista, el modo claro u oscuro y la
 * cuenta. La sincronización y el freno son automáticos: "Detener todo" está en el menú del ícono
 * junto al reloj, y "Sincronizar ahora" solo en la copia de desarrollo que sincroniza con el botón.
 */
export function Topbar({ cuenta, accountOpen, onAccount }: { cuenta: string; accountOpen: boolean; onAccount: () => void }) {
  const view = syncView(useSyncState(), useBrakeState())
  const updates = useUpdates()
  const dark = useDark()

  return (
    <header className="topbar">
      {updates?.status === 'ready' && (
        <button
          type="button"
          className="btn btn-outline"
          title={`Instala la versión ${updates.latest} y vuelve a abrir Colmena`}
          onClick={() => void window.app.updates.install()}
        >
          <Icon name="system_update_alt" />
          Actualizar
        </button>
      )}
      {view?.canSyncNow && (
        <button type="button" className="btn btn-ghost topbar-btn" onClick={() => void window.app.sync.now()}>
          <Icon name="sync" />
          Sincronizar ahora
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
        data-tour="cuenta"
        aria-label={`Cuenta de MIeL: ${cuenta}`}
        aria-current={accountOpen ? 'page' : undefined}
        onClick={onAccount}
      >
        {initials(cuenta)}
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
