import { useEffect, useState } from 'react'
import type { AuthState } from '../../shared/auth'
import type { MateriaResumen } from '../../shared/materias'
import { useToast } from './Toasts'
import { Icon } from './ui'
import { useUpdates } from './useUpdates'
import { accountName } from './view/account'
import { canCheck, updateLine } from './view/updates'
import { CalendarSection } from './CalendarSection'

type SessionState = Extract<AuthState, { status: 'signedIn' | 'offline' }>

/** La cuenta de MIeL: con qué usuario está conectada la app, cerrar sesión y qué materias sigue. */
export function AccountView({ auth, onTour }: { auth: SessionState; onTour: () => void }) {
  const online = auth.status === 'signedIn'

  return (
    <>
      <header className="page-head">
        <div>
          <h1 className="page-title">Cuenta</h1>
          <p className="page-sub">{online ? 'Conectada a MIeL.' : 'Sin conexión con MIeL.'}</p>
        </div>
      </header>

      <section className="panel account-card" aria-label="Cuenta de MIeL">
        <p>
          {online ? 'Conectado a MIeL como ' : 'Cuenta guardada: '}
          <strong>{accountName(auth)}</strong>
        </p>

        {!online && (
          <p className="notice notice-error" role="alert">
            <Icon name="cloud_off" />
            <span>{auth.detalle}</span>
          </p>
        )}

        <div className="actions">
          {!online && (
            <button type="button" className="btn btn-primary" onClick={() => void window.app.auth.retry()}>
              Reintentar
            </button>
          )}
          <button type="button" className="btn btn-secondary" onClick={() => void window.app.auth.signOut()}>
            <Icon name="logout" />
            {online ? 'Cerrar sesión' : 'Usar otra cuenta'}
          </button>
          <button type="button" className="btn btn-ghost" onClick={onTour}>
            <Icon name="tour" />
            Ver el recorrido
          </button>
        </div>

        <p className="hint">
          Cerrar sesión borra de esta PC el usuario, la contraseña, la sesión guardada y los datos de la cuenta.
        </p>
      </section>

      <FollowedMaterias />
      <Simulation />
      <CalendarSection />
      <Updates />
    </>
  )
}

/** El modo simulación de las entregas: hace todos los pasos menos el envío. Empieza prendido. */
function Simulation() {
  const [on, setOn] = useState<boolean | null>(null)
  const [busy, setBusy] = useState(false)
  const toast = useToast()

  useEffect(() => {
    let active = true
    void window.app.entregas.getSimulation().then((value) => active && setOn(value))
    return () => {
      active = false
    }
  }, [])

  const toggle = async () => {
    setBusy(true)
    try {
      setOn(await window.app.entregas.setSimulation(!on))
    } catch {
      toast({ tone: 'error', text: 'No se pudo cambiar el modo simulación. Probá de nuevo.' })
    } finally {
      setBusy(false)
    }
  }

  if (on === null) return null
  return (
    <section className="panel account-card" aria-labelledby="entregas">
      <h2 id="entregas" className="section-title">
        Entregas
      </h2>
      <button type="button" role="switch" aria-checked={on} className="switch" disabled={busy} onClick={() => void toggle()}>
        <span className="switch-track" aria-hidden="true" />
        Modo simulación
      </button>
      <p className="hint">
        {on
          ? 'Prendido: una entrega hace todos los pasos menos el envío, y no llega nada a MIeL.'
          : 'Apagado: al terminar la cuenta para deshacer, la entrega se envía a MIeL.'}
      </p>
    </section>
  )
}

/** La versión instalada y la búsqueda de versiones nuevas, que también corre sola una vez por día. */
function Updates() {
  const state = useUpdates()
  if (state === null) return null

  return (
    <section className="panel account-card" aria-labelledby="actualizaciones">
      <h2 id="actualizaciones" className="section-title">
        Actualizaciones
      </h2>
      <p>
        Versión instalada: <strong>{state.current}</strong>
      </p>
      <p className="hint" role="status">
        {updateLine(state)}
      </p>
      {state.status !== 'disabled' && (
        <div className="actions">
          {state.status === 'ready' ? (
            <button type="button" className="btn btn-primary" onClick={() => void window.app.updates.install()}>
              <Icon name="system_update_alt" />
              Actualizar
            </button>
          ) : (
            <button type="button" className="btn btn-secondary" disabled={!canCheck(state)} onClick={() => void window.app.updates.check()}>
              <Icon name="refresh" />
              Buscar actualizaciones
            </button>
          )}
        </div>
      )}
    </section>
  )
}

/** El interruptor para seguir cada materia. Las que no se siguen no se leen en MIeL. */
function FollowedMaterias() {
  const [list, setList] = useState<MateriaResumen[]>([])
  const [busy, setBusy] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    const load = () => void window.app.materias.list().then((l) => active && setList(l))
    const unsubscribe = window.app.materias.onChange(load)
    load()
    return () => {
      active = false
      unsubscribe()
    }
  }, [])

  const toggle = async (m: MateriaResumen) => {
    setBusy(m.id)
    try {
      setList(await window.app.materias.follow(m.id, !m.seguida))
    } finally {
      setBusy(null)
    }
  }

  if (list.length === 0) return null
  return (
    <section className="panel account-card" aria-labelledby="seguidas">
      <h2 id="seguidas" className="section-title">
        Materias que sigue la app
      </h2>
      <ul className="follow-list">
        {list.map((m) => (
          <li key={m.id}>
            <button type="button" role="switch" aria-checked={m.seguida} className="switch" disabled={busy === m.id} onClick={() => void toggle(m)}>
              <span className="switch-track" aria-hidden="true" />
              {m.nombre}
            </button>
          </li>
        ))}
      </ul>
      <p className="hint">Las que no sigue no se leen en MIeL ni avisan. Lo que ya estaba guardado se sigue viendo.</p>
    </section>
  )
}
