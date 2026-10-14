import { useSyncState } from './useSyncState'

// Horas de 0 a 23, como las escribe MIeL.
const CLOCK = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } as const
const TIME = new Intl.DateTimeFormat('es-AR', CLOCK)
const DAY_AND_TIME = new Intl.DateTimeFormat('es-AR', { weekday: 'short', day: 'numeric', ...CLOCK })

/** Hora sola si es hoy; con el día si es otro. */
function when(iso: string): string {
  const date = new Date(iso)
  const today = date.toDateString() === new Date().toDateString()
  return today ? TIME.format(date) : DAY_AND_TIME.format(date)
}

export function SyncStatus() {
  const sync = useSyncState()
  if (sync === null || sync.status === 'stopped') return null

  const running = sync.status === 'running'
  const next =
    sync.status === 'running' ? 'sincronizando ahora…' : sync.status === 'manualOnly' ? 'solo con el botón' : when(sync.nextAt)

  return (
    <div className="sync">
      <dl>
        <dt>Última sincronización</dt>
        <dd>{sync.lastAt ? when(sync.lastAt) : 'todavía no hubo'}</dd>
        <dt>Próxima</dt>
        <dd>{next}</dd>
      </dl>

      {!running && sync.lastError && (
        <p className="notice notice-error" role="alert">
          El último intento falló: {sync.lastError}
        </p>
      )}

      <button type="button" className="secondary" disabled={running} onClick={() => void window.app.sync.now()}>
        {running ? 'Sincronizando…' : 'Actualizar ahora'}
      </button>

      {sync.status === 'manualOnly' && (
        <p className="hint">
          La sincronización automática está apagada en esta copia de desarrollo. Para prenderla, abrí la app con
          npm run dev:auto.
        </p>
      )}
    </div>
  )
}
