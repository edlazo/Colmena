import { Icon } from './ui'
import { useBrakeState } from './useBrakeState'

const CLOCK = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } as const
const DAY_AND_TIME = new Intl.DateTimeFormat('es-AR', { weekday: 'short', day: 'numeric', ...CLOCK })

/** Franja de alerta arriba de todo mientras el freno de emergencia no deja salir peticiones. */
export function BrakeBanner() {
  const brake = useBrakeState()
  if (brake === null || brake.status === 'running') return null

  if (brake.status === 'cooling') {
    return (
      <section className="strip strip-wait" role="status">
        <Icon name="hourglass_top" />
        <p className="strip-text">
          <strong>Pausa por errores.</strong> {brake.motivo}
        </p>
        <StopButton />
      </section>
    )
  }

  return (
    <section className="strip" role="alert">
      <Icon name="pause_circle" />
      <div className="strip-text">
        <p>
          <strong>Sincronización detenida.</strong> {brake.motivo}
        </p>
        <p className="hint">
          No sale ninguna petición a MIeL desde el {DAY_AND_TIME.format(new Date(brake.since))}.
          {brake.until
            ? ` Se reanuda sola el ${DAY_AND_TIME.format(new Date(brake.until))}.`
            : ' Sigue así aunque cierres la app, hasta que la reanudes.'}
        </p>
      </div>
      {brake.until === null ? (
        <button type="button" className="btn btn-primary" onClick={() => void window.app.brake.resume()}>
          <Icon name="play_arrow" />
          Reanudar
        </button>
      ) : (
        <StopButton />
      )}
    </section>
  )
}

/** Mientras el freno se vaya a levantar solo, se puede detener del todo. */
function StopButton() {
  return (
    <button type="button" className="btn btn-danger" onClick={() => void window.app.brake.stop()}>
      <Icon name="pan_tool" />
      Detener todo
    </button>
  )
}
