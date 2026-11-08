import { Hex, Icon } from './ui'
import { useBrakeState } from './useBrakeState'
import { useSyncState } from './useSyncState'
import { syncView, type SyncTone } from './view/syncView'

const HEX_COLORS: Record<SyncTone, { background: string; color: string }> = {
  ok: { background: '#6EFFDD', color: '#004A39' },
  running: { background: '#6EFFDD', color: '#004A39' },
  paused: { background: 'var(--honey-soft)', color: 'var(--honey-ink)' },
  stopped: { background: '#E53935', color: '#FFFFFF' },
  error: { background: 'var(--honey)', color: 'var(--on-honey)' }
}

/** Estado de la sincronización en la barra lateral. "Detener todo" está en el menú del ícono junto al reloj. */
export function SyncCard() {
  const view = syncView(useSyncState(), useBrakeState())
  if (view === null) return null

  return (
    <section className="side-card" aria-label="Estado de la sincronización" data-tour="sincronizacion">
      <div className="side-card-head">
        <Hex {...HEX_COLORS[view.tone]}>
          <Icon name={view.icon} size={18} />
        </Hex>
        <div>
          <div className="side-card-title" role="status">
            {view.title}
          </div>
          {view.detail && <div className="side-muted">{view.detail}</div>}
        </div>
      </div>

      <dl className="side-times">
        <dt>Última vuelta</dt>
        <dd>{view.last}</dd>
        <dt>Próxima</dt>
        <dd>{view.next}</dd>
      </dl>

      {view.error && <p className="side-muted">Falló: {view.error}</p>}
    </section>
  )
}
