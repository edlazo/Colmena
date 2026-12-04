import { useEffect, useReducer, useRef, useState } from 'react'
import type { MateriaDetalle, MensajeDeMateria } from '../../shared/materias'
import { MAX_ASUNTO, MAX_TEXTO, type Docente } from '../../shared/mensajes'
import { Hex, Icon } from './ui'
import { useBrakeState } from './useBrakeState'
import { brakeBlock } from './view/delivery'
import { ipcMessage } from './view/ipc'
import { personName } from './view/materias'
import { FIRST_MESSAGE_STEP, messageStep, recipientKey, recipientName, sentBoxPath, sentMessagePath, subjectProblem, textProblem, withPeriod } from './view/mensajes'
import { longDate } from './view/time'

/** A quién: la respuesta a un mensaje abierto, o un mensaje nuevo a los docentes de la materia. */
export type MessageTarget = { tipo: 'respuesta'; mensaje: MensajeDeMateria } | { tipo: 'nuevo' }

/**
 * Responder o redactar: escribir, confirmar con todo lo que va a salir y enviar. Sin cuenta para
 * deshacer ni modo simulación. Al terminar, Colmena busca el mensaje en la bandeja de enviados.
 */
export function MessageDialog({ materia, target, onClose }: { materia: MateriaDetalle; target: MessageTarget; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  const [step, dispatch] = useReducer(messageStep, FIRST_MESSAGE_STEP)
  const brake = useBrakeState()
  const [texto, setTexto] = useState('')
  const [asunto, setAsunto] = useState('')
  /** Los docentes de Redactar: `null` mientras se leen. */
  const [docentes, setDocentes] = useState<Docente[] | null>(null)
  const [docentesError, setDocentesError] = useState<string | null>(null)
  /** Cuántas veces se pidieron los docentes: "Reintentar" los vuelve a leer. */
  const [lecturas, setLecturas] = useState(0)
  const [destinatario, setDestinatario] = useState('')
  const respuesta = target.tipo === 'respuesta' ? target.mensaje : null

  useEffect(() => ref.current?.showModal(), [])
  useEffect(() => {
    if (respuesta) return
    let active = true
    setDocentes(null)
    setDocentesError(null)
    window.app.mensajes.teachers(materia.id).then(
      (lista) => {
        if (!active) return
        setDocentes(lista)
        setDestinatario((d) => d || (lista[0] ? recipientKey(lista[0]) : ''))
      },
      (err: unknown) => active && setDocentesError(`No se pudo leer a quién escribirle en MIeL: ${withPeriod(ipcMessage(err))}`)
    )
    return () => {
      active = false
    }
  }, [lecturas])

  const elegido = docentes?.find((d) => recipientKey(d) === destinatario)
  const para = respuesta ? personName(respuesta.remitente) : elegido ? recipientName(elegido) : ''
  const paraEnFrase = respuesta || !elegido ? para : recipientName(elegido, true)

  // La misma confirmación (`step.token`) no sale dos veces: si este efecto corre de nuevo, vuelve su resultado.
  useEffect(() => {
    if (step.name !== 'enviando') return
    let active = true
    const mandarIgual = step.mandarIgual
    const envio = respuesta
      ? window.app.mensajes.reply({ comisionId: materia.id, mensajeId: respuesta.id, texto, mandarIgual }, step.token)
      : window.app.mensajes.compose({ comisionId: materia.id, destinatario: { tipo: elegido!.tipo, id: elegido!.id }, asunto, texto, mandarIgual }, step.token)
    envio.then(
      (resultado) => active && dispatch({ type: 'resultado', resultado }),
      (err: unknown) => active && dispatch({ type: 'noEnviado', error: ipcMessage(err) })
    )
    return () => {
      active = false
    }
    // Solo al entrar en "enviando": lo demás no cambia mientras dura.
  }, [step.name])

  const close = () => ref.current?.close()
  const blocked = brakeBlock(brake, 'mandar el mensaje')
  const title = respuesta ? 'Responder mensaje' : 'Mensaje nuevo'

  return (
    <dialog
      ref={ref}
      className="delivery"
      aria-labelledby="mensaje-titulo"
      onClose={onClose}
      onCancel={(e) => {
        // Mientras sale no se cierra, y Esc no borra lo escrito (el texto o el asunto): para eso está "Cancelar".
        const escrito = texto.trim() !== '' || asunto.trim() !== ''
        const conLoEscrito = step.name === 'escribir' || step.name === 'confirmar' || step.name === 'anteriorSinEncontrar'
        if (step.name === 'enviando' || (conLoEscrito && escrito)) e.preventDefault()
      }}
    >
      {(step.name === 'escribir' || step.name === 'confirmar') && (
        <header className="delivery-head">
          <div className="delivery-what">
            <h1 id="mensaje-titulo">{step.name === 'confirmar' ? 'Revisá el mensaje' : title}</h1>
            <p className="hint">{materia.nombre}</p>
          </div>
          <button type="button" className="btn btn-ghost btn-small rem-icon" aria-label="Cerrar" onClick={close}>
            <Icon name="close" />
          </button>
        </header>
      )}

      {step.name === 'escribir' && (
        <WriteStep
          respuesta={respuesta}
          para={para}
          docentes={docentes}
          docentesError={docentesError}
          onRetryTeachers={() => setLecturas((n) => n + 1)}
          destinatario={destinatario}
          setDestinatario={setDestinatario}
          asunto={asunto}
          setAsunto={setAsunto}
          texto={texto}
          setTexto={setTexto}
          onCancel={close}
          onSend={() => dispatch({ type: 'enviar' })}
        />
      )}

      {step.name === 'confirmar' && (
        <>
          <div className="delivery-body">
            <dl className="delivery-sum">
              <dt>Materia</dt>
              <dd>{materia.nombre}</dd>
              <dt>Para</dt>
              <dd>
                <strong>{para}</strong>
              </dd>
              <dt>{respuesta ? 'Responde a' : 'Asunto'}</dt>
              <dd>{respuesta ? respuesta.asunto : asunto}</dd>
            </dl>
            <div className="mail-preview" aria-label="Texto del mensaje">
              {texto}
            </div>
            <p className="notice notice-warn">
              <Icon name="send" />
              <span>
                <strong>Un mensaje enviado no se puede borrar ni corregir.</strong> Al tocar "Enviar" sale a MIeL.
              </span>
            </p>
            {blocked && (
              <p className="notice notice-warn" role="status">
                <Icon name="front_hand" />
                {blocked}
              </p>
            )}
            {step.error && (
              <p className="notice notice-error" role="alert">
                <Icon name="error" />
                {withPeriod(step.error)} No se mandó nada a MIeL.
              </p>
            )}
          </div>
          <footer className="delivery-foot">
            <button type="button" className="btn btn-ghost" onClick={() => dispatch({ type: 'editar' })}>
              <Icon name="arrow_back" />
              Editar
            </button>
            <button type="button" className="btn btn-secondary" onClick={close}>
              Cancelar
            </button>
            <button type="button" className="btn btn-primary" disabled={blocked !== null} onClick={() => dispatch({ type: 'aceptar', token: crypto.randomUUID() })}>
              <Icon name="send" />
              Enviar
            </button>
          </footer>
        </>
      )}

      {step.name === 'enviando' && (
        <div className="delivery-center" aria-busy="true">
          <Hex size={84} background="var(--brand-soft)" color="var(--brand-ink)">
            <Icon name="progress_activity" size={36} style={{ animation: 'spin 1.2s linear infinite' }} />
          </Hex>
          <h1 id="mensaje-titulo">Enviando el mensaje a MIeL</h1>
          <div className="delivery-bar delivery-bar-busy" role="progressbar" aria-label="Enviando">
            <div className="delivery-bar-run" />
          </div>
          <p className="delivery-lead">Para {paraEnFrase}.</p>
          <p className="hint">Puede tardar unos minutos: después de mandarlo, Colmena lo busca en tu bandeja de enviados. Ya no se puede deshacer.</p>
        </div>
      )}

      {step.name === 'enviado' && (
        <>
          <div className="delivery-center delivery-center-top">
            <Hex size={84} background="var(--brand-ink)" color="var(--on-brand)">
              <Icon name="mark_email_read" size={40} />
            </Hex>
            <h1 id="mensaje-titulo">Mensaje enviado</h1>
            <p className="delivery-lead">
              Para {paraEnFrase}. Figura en tu bandeja de enviados de MIeL desde el {longDate(step.enMiel.fecha)}.
            </p>
          </div>
          <footer className="delivery-foot">
            <button type="button" className="btn btn-secondary" onClick={() => void window.app.miel.open(sentMessagePath(materia.id, step.enMiel.id))}>
              <Icon name="open_in_new" />
              Ver en MIeL
            </button>
            <button type="button" className="btn btn-primary" autoFocus onClick={close}>
              Listo
            </button>
          </footer>
        </>
      )}

      {step.name === 'sinConfirmar' && (
        <>
          <div className="delivery-center delivery-center-top">
            <Hex size={84} background="var(--danger-soft)" color="var(--danger)">
              <Icon name="cloud_off" size={40} />
            </Hex>
            <h1 id="mensaje-titulo">No pude confirmar el mensaje</h1>
            <p className="delivery-lead" role="alert">
              Salió hacia MIeL, pero no aparece en tu bandeja de enviados. Puede que haya llegado igual: revisala en MIeL antes de volver a escribirlo.
            </p>
          </div>
          <div className="delivery-body">
            <p className="notice notice-warn">
              <Icon name="content_copy" />
              <span>
                <strong>No lo mandes de nuevo sin revisar.</strong> Si lo volvés a mandar desde Colmena a la misma persona y con el mismo texto, primero lo busca en tu
                bandeja de enviados: si no lo encuentra, no lo manda sin que lo revises.
              </span>
            </p>
            <p className="hint">Detalle técnico: {withPeriod(step.detalle)}</p>
          </div>
          <footer className="delivery-foot">
            <button type="button" className="btn btn-ghost" onClick={close}>
              Cerrar
            </button>
            <button type="button" className="btn btn-primary" autoFocus onClick={() => void window.app.miel.open(sentBoxPath(materia.id))}>
              <Icon name="open_in_new" />
              Revisar en MIeL
            </button>
          </footer>
        </>
      )}

      {step.name === 'anteriorSinEncontrar' && (
        <>
          <div className="delivery-center delivery-center-top">
            <Hex size={84} background="var(--honey-soft)" color="var(--honey-ink)">
              <Icon name="search_off" size={40} />
            </Hex>
            <h1 id="mensaje-titulo">Revisá antes de mandarlo de nuevo</h1>
            <p className="delivery-lead" role="alert">
              Uno igual, para {paraEnFrase}, quedó sin confirmar y no aparece en tu bandeja de enviados. Puede que haya llegado y Colmena no lo reconozca.
            </p>
          </div>
          <div className="delivery-body">
            <p className="notice notice-warn">
              <Icon name="content_copy" />
              <span>
                <strong>No se mandó nada.</strong> Revisá tu bandeja de enviados en MIeL. Si el mensaje no está, tocá "Mandarlo igual".
              </span>
            </p>
            {blocked && (
              <p className="notice notice-warn" role="status">
                <Icon name="front_hand" />
                {blocked}
              </p>
            )}
          </div>
          <footer className="delivery-foot">
            <button type="button" className="btn btn-ghost" onClick={close}>
              Cerrar
            </button>
            <button type="button" className="btn btn-secondary" disabled={blocked !== null} onClick={() => dispatch({ type: 'mandarIgual', token: crypto.randomUUID() })}>
              <Icon name="send" />
              Mandarlo igual
            </button>
            <button type="button" className="btn btn-primary" autoFocus onClick={() => void window.app.miel.open(sentBoxPath(materia.id))}>
              <Icon name="open_in_new" />
              Revisar en MIeL
            </button>
          </footer>
        </>
      )}
    </dialog>
  )
}

/** El texto, y en un mensaje nuevo también el docente y el asunto. */
function WriteStep({
  respuesta,
  para,
  docentes,
  docentesError,
  onRetryTeachers,
  destinatario,
  setDestinatario,
  asunto,
  setAsunto,
  texto,
  setTexto,
  onCancel,
  onSend
}: {
  respuesta: MensajeDeMateria | null
  para: string
  docentes: Docente[] | null
  docentesError: string | null
  onRetryTeachers: () => void
  destinatario: string
  setDestinatario: (key: string) => void
  asunto: string
  setAsunto: (text: string) => void
  texto: string
  setTexto: (text: string) => void
  onCancel: () => void
  onSend: () => void
}) {
  // Los problemas se muestran recién al intentar enviar, no mientras se escribe.
  const [tried, setTried] = useState(false)
  const problems = [respuesta ? null : subjectProblem(asunto), textProblem(texto)]
  const [asuntoProblem, textoProblem] = tried ? problems : [null, null]
  const ready = respuesta !== null || (docentes !== null && docentes.length > 0)

  return (
    <>
      <div className="delivery-body">
        {respuesta ? (
          <dl className="delivery-sum">
            <dt>Para</dt>
            <dd>
              <strong>{para}</strong>
            </dd>
            <dt>Responde a</dt>
            <dd>{respuesta.asunto}</dd>
          </dl>
        ) : (
          <>
            <label className="field">
              <span>Para</span>
              {docentes === null && !docentesError && <span className="hint">Leyendo los docentes en MIeL…</span>}
              {docentes !== null && docentes.length === 0 && <span className="hint">MIeL no muestra docentes a quienes escribirles en esta materia.</span>}
              {docentes !== null && docentes.length > 0 && (
                <select className="input" value={destinatario} onChange={(e) => setDestinatario(e.target.value)}>
                  {docentes.map((d) => (
                    <option key={recipientKey(d)} value={recipientKey(d)}>
                      {recipientName(d)}
                    </option>
                  ))}
                </select>
              )}
            </label>
            {docentesError && (
              <div className="notice notice-error" role="alert">
                <Icon name="error" />
                <span>{docentesError}</span>
                <button type="button" className="btn btn-secondary btn-small" onClick={onRetryTeachers}>
                  Reintentar
                </button>
              </div>
            )}
            <label className="field">
              <span>Asunto</span>
              <input className="input" value={asunto} maxLength={MAX_ASUNTO} aria-invalid={asuntoProblem ? true : undefined} onChange={(e) => setAsunto(e.target.value)} />
              {asuntoProblem && <span className="delivery-error">{asuntoProblem}</span>}
            </label>
          </>
        )}

        <label className="field">
          <span>Mensaje</span>
          <textarea
            className="input mail-write"
            rows={8}
            maxLength={MAX_TEXTO}
            value={texto}
            autoFocus
            aria-invalid={textoProblem ? true : undefined}
            onChange={(e) => setTexto(e.target.value)}
          />
          {textoProblem && <span className="delivery-error">{textoProblem}</span>}
        </label>
        <p className="hint">Solo texto, sin archivos. Para adjuntar algo, escribile desde MIeL.</p>
      </div>

      <footer className="delivery-foot">
        <button type="button" className="btn btn-ghost" onClick={onCancel}>
          Cancelar
        </button>
        <button
          type="button"
          className="btn btn-primary"
          disabled={!ready}
          onClick={() => {
            setTried(true)
            if (problems.every((p) => p === null)) onSend()
          }}
        >
          <Icon name="send" />
          Enviar
        </button>
      </footer>
    </>
  )
}
