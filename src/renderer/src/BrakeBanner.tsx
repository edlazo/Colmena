import { useBrakeState } from './useBrakeState'

const CLOCK = { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } as const
const DAY_AND_TIME = new Intl.DateTimeFormat('es-AR', { weekday: 'short', day: 'numeric', ...CLOCK })

/** Aviso arriba de todo mientras el freno de emergencia no deja salir peticiones. */
export function BrakeBanner() {
  const brake = useBrakeState()
  if (brake === null || brake.status === 'running') return null

  if (brake.status === 'cooling') {
    return (
      <section className="brake brake-wait" role="status">
        <strong>Pausa por errores</strong>
        <p>{brake.motivo}</p>
        <StopButton />
      </section>
    )
  }

  return (
    <section className="brake" role="alert">
      <strong>Freno de emergencia activado</strong>
      <p>{brake.motivo}</p>
      <p className="hint">
        No sale ninguna petición a MIeL desde {DAY_AND_TIME.format(new Date(brake.since))}.
        {brake.until
          ? ` Se reanuda solo el ${DAY_AND_TIME.format(new Date(brake.until))}.`
          : ' Sigue así aunque cierres la app, hasta que toques "Reanudar".'}
      </p>
      {brake.until === null ? (
        <button type="button" onClick={() => void window.app.brake.resume()}>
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
    <button type="button" className="secondary danger" onClick={() => void window.app.brake.stop()}>
      Detener todo
    </button>
  )
}
