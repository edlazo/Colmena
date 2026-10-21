import { useEffect, useState, type ReactNode } from 'react'
import type { CalendarState } from '../../shared/calendar'
import { Icon } from './ui'
import { useNow } from './usePanel'
import { accountInitial, connectedLine, expiredLine } from './view/calendar'

/** Google Calendar en Cuenta: las entregas confirmadas avisan en el celular aunque la PC esté apagada. */
export function CalendarSection() {
  const [state, setState] = useState<CalendarState | null>(null)
  // Desconectar espera la sincronización en curso y borra el calendario en Google: puede tardar.
  const [disconnecting, setDisconnecting] = useState(false)
  const now = useNow()

  useEffect(() => {
    const unsubscribe = window.app.calendar.onChange(setState)
    void window.app.calendar.getState().then(setState)
    return unsubscribe
  }, [])

  // Una versión armada sin el cliente de Google no muestra la sección.
  if (state === null || state.status === 'unavailable') return null

  const disconnect = async () => {
    setDisconnecting(true)
    try {
      await window.app.calendar.disconnect()
    } finally {
      setDisconnecting(false)
    }
  }

  const connect = (
    <button type="button" className="btn btn-primary" onClick={() => void window.app.calendar.connect()}>
      <Icon name="add_link" />
      Conectar
    </button>
  )

  return (
    <section className="panel account-card" aria-labelledby="google-calendar">
      <h2 id="google-calendar" className="section-title">
        Google Calendar
      </h2>

      {state.status === 'disconnected' && (
        <>
          <p>
            Las entregas confirmadas aparecen en un calendario “Colmena” de tu cuenta de Google, con avisos 3 días, 1 día y 3 horas antes. Así te
            enterás en el celular aunque la PC esté apagada.
          </p>
          <div className="actions">{connect}</div>
          <p className="hint">
            Se abre el navegador para que elijas la cuenta. Colmena solo puede ver y cambiar el calendario que crea: el resto de tu calendario no
            lo toca.
          </p>
        </>
      )}

      {state.status === 'connecting' && (
        <>
          <p className="notice notice-info" role="status">
            <Icon name="open_in_browser" />
            <span>Seguí en el navegador: elegí tu cuenta de Google y tocá “Permitir”. Cuando termines, volvé a Colmena.</span>
          </p>
          <div className="actions">
            <button type="button" className="btn btn-ghost" onClick={() => void window.app.calendar.cancel()}>
              Cancelar
            </button>
          </div>
        </>
      )}

      {state.status === 'connected' && (
        <>
          <Account email={state.email} detail={connectedLine(state, now)}>
            <span className="tag tag-ok">
              <Icon name="check_circle" />
              Conectado
            </span>
          </Account>
          {state.error && (
            <p className="notice notice-error" role="alert">
              <Icon name="sync_problem" />
              <span>{state.error}</span>
            </p>
          )}
          <p className="hint">Las fechas por verificar no van al calendario hasta que las confirmes. Si una entrega ya figura en MIeL, su evento se borra.</p>
          <div className="actions">
            <button type="button" className="btn btn-secondary" disabled={disconnecting} onClick={() => void disconnect()}>
              <Icon name="link_off" />
              {disconnecting ? 'Desconectando…' : 'Desconectar'}
            </button>
          </div>
          <p className="hint">
            Desconectar (o cerrar sesión) borra de tu cuenta de Google el calendario “Colmena” entero, con sus avisos y con lo que le hayas agregado
            a mano.
          </p>
        </>
      )}

      {state.status === 'expired' && (
        <>
          <Account email={state.email} detail={null}>
            <span className="tag tag-danger">
              <Icon name="error" />
              Sin permiso
            </span>
          </Account>
          <p className="notice notice-error" role="alert">
            <Icon name="sync_problem" />
            <span>
              Google ya no deja que Colmena actualice tu calendario: el permiso venció o lo quitaste desde tu cuenta de Google. Hasta que vuelvas a
              conectar, las entregas nuevas no llegan al celular.
            </span>
          </p>
          <div className="actions">
            <button type="button" className="btn btn-primary" onClick={() => void window.app.calendar.connect()}>
              <Icon name="refresh" />
              Volver a conectar
            </button>
            <button type="button" className="btn btn-ghost" disabled={disconnecting} onClick={() => void disconnect()}>
              {disconnecting ? 'Desconectando…' : 'Desconectar'}
            </button>
          </div>
          {expiredLine(state.syncedAt, now) && <p className="hint">{expiredLine(state.syncedAt, now)}</p>}
        </>
      )}

      {state.status === 'leftover' && (
        <>
          <p className="notice notice-warn" role="alert">
            <Icon name="cloud_off" />
            <span>
              {state.reason === 'offline' ? 'No había internet al desconectar' : 'Google ya no daba permiso a Colmena al desconectar'} y el calendario
              “Colmena” quedó en tu cuenta de Google. Sus avisos van a seguir llegando al celular hasta que lo borres desde Google Calendar.
            </span>
          </p>
          <div className="actions">
            <button type="button" className="btn btn-secondary" onClick={() => void window.app.calendar.openGoogle()}>
              <Icon name="open_in_new" />
              Abrir Google Calendar
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => void window.app.calendar.dismiss()}>
              Ya lo borré
            </button>
          </div>
          <p className="hint">
            Si volvés a conectar la misma cuenta, Colmena sigue usando ese calendario. Para conectar otra, borrá antes el viejo: así no quedan dos
            calendarios “Colmena”.
          </p>
          <div className="actions">{connect}</div>
        </>
      )}
    </section>
  )
}

/** La cuenta de Google: su letra, el mail y, a la derecha, cómo está. */
function Account({ email, detail, children }: { email: string | null; detail: string | null; children: ReactNode }) {
  return (
    <div className="calendar-who">
      <span className="calendar-who-avatar" aria-hidden="true">
        {accountInitial(email)}
      </span>
      <span className="calendar-who-text">
        <strong>{email ?? 'Tu cuenta de Google'}</strong>
        {detail && <span>{detail}</span>}
      </span>
      {children}
    </div>
  )
}
