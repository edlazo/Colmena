import { useEffect, useReducer, useRef, useState, type Dispatch, type DragEvent } from 'react'
import { MAX_MENSAJE, type FormularioDeEntrega, type OpcionDeEntrega } from '../../shared/entregas'
import type { MateriaDetalle, PracticaDeMateria } from '../../shared/materias'
import { Hex, Icon } from './ui'
import { useBrakeState } from './useBrakeState'
import { useNow } from './usePanel'
import {
  brakeBlock,
  deliveryNumber,
  deliveryOrdinal,
  deliveryStep,
  dropProblem,
  fileProblem,
  fileSize,
  FIRST_STEP,
  groupChoices,
  practiceNotes,
  resultEvent,
  secondsLeft,
  UNDO_SECONDS,
  type DeliveryEvent
} from './view/delivery'
import { personName, practicaFormato, sentence, URGENCY_TONE } from './view/materias'
import { countdown, longDate, shortDate, urgency } from './view/time'

const STEPS = ['Archivo', 'Confirmar', 'Enviar']

// shortcut: entregar llega solo a npm run dev y dev:fake; se abre a todos con el envío real, al final de la etapa 3.
export const deliveriesEnabled = import.meta.env.DEV

/** "Todos los docentes de la comisión" queda como está; un docente, como "Ana Docente". */
const optionName = (o: OpcionDeEntrega) => (o.id === '0' ? o.nombre : personName(o.nombre))

/**
 * "Entregar práctica": elegir el archivo y revisarlo junto con la práctica, confirmar con el
 * formulario de MIeL, esperar los 10 segundos para deshacer y enviar. En modo simulación hace
 * todo menos el envío. `vence` es el cierre que se muestra, con hora, si se conoce.
 */
export function DeliveryDialog({
  materia,
  practica,
  vence,
  onClose
}: {
  materia: MateriaDetalle
  practica: PracticaDeMateria
  vence: string | null
  onClose: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const [step, dispatch] = useReducer(deliveryStep, FIRST_STEP)
  const [file, setFile] = useState<File | null>(null)
  const brake = useBrakeState()
  const [docente, setDocente] = useState('')
  const [grupo, setGrupo] = useState('')
  const [mensaje, setMensaje] = useState('')
  /** Si está prendido el modo simulación; `null` mientras se pregunta. */
  const [simulada, setSimulada] = useState<boolean | null>(null)

  useEffect(() => ref.current?.showModal(), [])
  useEffect(() => {
    let active = true
    void window.app.entregas.getSimulation().then((on) => active && setSimulada(on))
    return () => {
      active = false
    }
  }, [])

  const close = () => ref.current?.close()

  const readForm = async () => {
    dispatch({ type: 'continuar' })
    try {
      const form = await window.app.entregas.form(materia.id, practica.id)
      if (form) {
        // Lo mismo que elige MIeL: la primera opción, salvo que ya se haya elegido otra.
        const grupos = groupChoices(form)
        setDocente((d) => (form.docentes.some((o) => o.id === d) ? d : form.docentes[0]!.id))
        setGrupo((g) => (grupos.some((o) => o.id === g) ? g : (grupos[0]?.id ?? '')))
      }
      dispatch({ type: 'leido', form })
    } catch {
      // Si falló porque saltó el freno, arriba ya aparece el aviso del freno con qué hacer.
      dispatch({ type: 'fallo', error: 'No se pudo leer el formulario de entrega de MIeL. Probá de nuevo en un rato.' })
    }
  }

  // Mientras corre la cuenta (y hasta que el envío arranca) no se instala una actualización. Un
  // solo aviso para los dos pasos: así no queda un hueco entre que termina la cuenta y sale el envío.
  const delivering = step.name === 'cuenta' || step.name === 'enviando'
  useEffect(() => {
    if (!delivering) return
    void window.app.entregas.countdown(true)
    return () => void window.app.entregas.countdown(false)
  }, [delivering])

  // Al llegar a 0 sale el envío. En modo simulación el proceso principal lo arma y lo revisa, pero no lo manda.
  // Si este efecto corre dos veces, la misma confirmación (`envio.token`) no sale de nuevo: vuelve su resultado.
  useEffect(() => {
    if (step.name !== 'enviando' || !file) return
    let active = true
    const pedido = { comisionId: materia.id, practicaId: practica.id, docente, grupo: step.form.grupal ? grupo : null, mensaje }
    // Sin red de por medio la simulación es instantánea: Enviando queda un segundo para que se vea el paso.
    const shown = new Promise((resolve) => setTimeout(resolve, 1000))
    Promise.all([window.app.entregas.send(pedido, file, step.envio), shown]).then(
      ([resultado]) => active && dispatch(resultEvent(resultado)),
      (err: unknown) => active && dispatch({ type: 'noEnviada', error: ipcMessage(err) })
    )
    return () => {
      active = false
    }
    // Solo al entrar en "enviando": lo demás no cambia mientras dura.
  }, [step.name])

  const pickFile = (picked: File | null) => {
    setFile(picked)
    dispatch({ type: 'cambiarArchivo' })
  }

  return (
    <dialog
      ref={ref}
      className={simulada ? 'delivery delivery-simulated' : 'delivery'}
      aria-labelledby="entrega-titulo"
      onClose={onClose}
      // Durante la cuenta, Esc es "Deshacer" y no cierra el diálogo.
      onCancel={(e) => {
        if (step.name === 'enviando') return e.preventDefault()
        if (step.name !== 'cuenta') return
        e.preventDefault()
        dispatch({ type: 'deshacer', motivo: null })
      }}
    >
      {simulada && <SimulationBanner />}

      {(step.name === 'archivo' || step.name === 'leyendo' || step.name === 'confirmar') && (
        <>
          <header className="delivery-head">
            <div className="delivery-what">
              <h1 id="entrega-titulo">Entregar práctica</h1>
              <p className="delivery-practica">{practica.nombre}</p>
              <p className="hint">{materia.nombre}</p>
            </div>
            <button type="button" className="btn btn-ghost btn-small rem-icon" aria-label="Cerrar" onClick={close}>
              <Icon name="close" />
            </button>
          </header>
          <Steps current={step.name === 'confirmar' ? 1 : 0} />
        </>
      )}

      {(step.name === 'archivo' || step.name === 'leyendo') && (
        <FileStep
          materia={materia}
          practica={practica}
          vence={vence}
          file={file}
          onFile={pickFile}
          reading={step.name === 'leyendo'}
          error={(step.name === 'archivo' && step.error) || null}
          blocked={brakeBlock(brake)}
          onContinue={() => void readForm()}
          onCancel={close}
        />
      )}

      {step.name === 'confirmar' && (
        <ConfirmStep
          materia={materia}
          practica={practica}
          vence={vence}
          file={file!}
          form={step.form}
          docente={docente}
          setDocente={setDocente}
          grupo={grupo}
          setGrupo={setGrupo}
          mensaje={mensaje}
          setMensaje={setMensaje}
          onBack={() => dispatch({ type: 'cambiarArchivo' })}
          onCancel={close}
          simulada={simulada}
          onConfirm={() => simulada !== null && dispatch({ type: 'confirmar', at: performance.now(), envio: { token: crypto.randomUUID(), simulada } })}
        />
      )}

      {step.name === 'cuenta' && (
        <Countdown
          startedAt={step.startedAt}
          file={file!}
          practica={practica}
          grupo={step.form.grupal ? step.form.grupos.find((o) => o.id === grupo)?.nombre : undefined}
          stopped={brakeBlock(brake) !== null}
          dispatch={dispatch}
        />
      )}

      {step.name === 'cancelada' && (
        <div className="delivery-center">
          <Hex size={84} background="var(--neutral-soft)" color="var(--text-2)">
            <Icon name="undo" size={36} />
          </Hex>
          <h1 id="entrega-titulo">Entrega cancelada</h1>
          <p className="delivery-lead">
            {step.motivo ? `${step.motivo} ` : ''}No se envió nada a MIeL. La práctica sigue como estaba y tu archivo queda elegido por si querés volver a intentarlo.
          </p>
          <div className="actions">
            <button type="button" className="btn btn-primary" onClick={() => dispatch({ type: 'volver' })}>
              Volver a la confirmación
            </button>
            <button type="button" className="btn btn-ghost" onClick={close}>
              Cerrar
            </button>
          </div>
        </div>
      )}

      {step.name === 'enviando' && (
        <div className="delivery-center" aria-busy="true">
          <Hex size={84} background="var(--brand-soft)" color="var(--brand-ink)">
            <Icon name="progress_activity" size={36} style={{ animation: 'spin 1.2s linear infinite' }} />
          </Hex>
          <h1 id="entrega-titulo">{step.envio.simulada ? 'Simulando el envío' : 'Enviando la entrega a MIeL'}</h1>
          <div className="delivery-bar delivery-bar-busy" role="progressbar" aria-label="Enviando">
            <div className="delivery-bar-run" />
          </div>
          <p className="delivery-lead">
            {file!.name} para {practica.nombre}.
          </p>
          <p className="hint">No cierres Colmena ni apagues la PC. Puede tardar hasta un minuto. Ya no se puede deshacer.</p>
        </div>
      )}

      {step.name === 'enviada' && step.enMiel && (
        <>
          <div className="delivery-center delivery-center-top">
            <Hex size={84} background="var(--brand-ink)" color="var(--on-brand)">
              <Icon name="task_alt" size={40} />
            </Hex>
            <h1 id="entrega-titulo">Entrega registrada en MIeL</h1>
            <p className="delivery-lead">{sentence(longDate(step.enMiel.fecha))}</p>
          </div>
          <dl className="delivery-sum delivery-receipt">
            <dt>Práctica</dt>
            <dd>
              <strong>{practica.nombre}</strong>
            </dd>
            <dt>Materia</dt>
            <dd>{materia.nombre}</dd>
            {step.form.grupal && (
              <>
                <dt>Grupo</dt>
                <dd>{step.form.grupos.find((o) => o.id === grupo)?.nombre}</dd>
              </>
            )}
            <dt>Archivo</dt>
            <dd>
              {step.comprobante.archivo}, {fileSize(step.comprobante.bytes)}
            </dd>
            <dt>En MIeL figura</dt>
            <dd className="dates">
              <span className="tag tag-ok">
                <Icon name="check_circle" />
                Entregada
              </span>
              {step.enMiel.numero ? `como ${step.enMiel.numero}.ª entrega` : null}
            </dd>
          </dl>
          <p className="hint delivery-note">
            Colmena volvió a leer la práctica en MIeL y la entrega aparece. Si tenías un recordatorio de esta práctica, pasó a Entregado y no te va a avisar más.
          </p>
          <footer className="delivery-foot">
            <button type="button" className="btn btn-secondary" onClick={() => void window.app.miel.open(practica.enlace)}>
              <Icon name="open_in_new" />
              Ver en MIeL
            </button>
            <button type="button" className="btn btn-primary" autoFocus onClick={close}>
              Listo
            </button>
          </footer>
        </>
      )}

      {step.name === 'enviada' && !step.enMiel && (
        <>
          <div className="delivery-center delivery-center-top">
            <Hex size={84} background="var(--honey-soft)" color="var(--honey-ink)">
              <Icon name="task_alt" size={40} />
            </Hex>
            <h1 id="entrega-titulo">Entrega simulada</h1>
            <p className="delivery-lead">Así se vería el comprobante. La práctica y su recordatorio siguen como estaban.</p>
          </div>
          <dl className="delivery-sum delivery-receipt">
            <dt>Práctica</dt>
            <dd>
              <strong>{practica.nombre}</strong>
            </dd>
            {step.form.grupal && (
              <>
                <dt>Grupo</dt>
                <dd>{step.form.grupos.find((o) => o.id === grupo)?.nombre}</dd>
              </>
            )}
            <dt>Archivo</dt>
            <dd>
              {step.comprobante.archivo}, {fileSize(step.comprobante.bytes)}
            </dd>
            <dt>Se hubiera enviado</dt>
            <dd>
              {sentence(longDate(step.comprobante.fecha))}, como {deliveryOrdinal(practica)}
            </dd>
          </dl>
          <footer className="delivery-foot">
            <TurnOffSimulation onOff={() => setSimulada(false)} />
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
            <h1 id="entrega-titulo">No pude confirmar la entrega</h1>
            <p className="delivery-lead" role="alert">
              El archivo salió, pero MIeL no respondió como se esperaba. Puede que la entrega haya llegado igual: revisala en MIeL antes de hacer otra cosa.
            </p>
          </div>
          <div className="delivery-body">
            <p className="notice notice-warn">
              <Icon name="content_copy" />
              <span>
                <strong>No la vuelvas a entregar sin revisar.</strong> Si ya figura, una nueva entrega quedaría como otra entrega más.
              </span>
            </p>
            <p className="hint">
              Colmena va a revisar la lista de prácticas en la próxima vuelta y te avisa si la encuentra. Detalle técnico: {step.detalle},{' '}
              {shortDate(step.comprobante.fecha)}.
            </p>
          </div>
          <footer className="delivery-foot">
            <button type="button" className="btn btn-ghost" onClick={close}>
              Cerrar
            </button>
            <button type="button" className="btn btn-primary" autoFocus onClick={() => void window.app.miel.open(practica.enlace)}>
              <Icon name="open_in_new" />
              Revisar en MIeL
            </button>
          </footer>
        </>
      )}

      {step.name === 'noEnviada' && (
        <div className="delivery-center">
          <Hex size={84} background="var(--danger-soft)" color="var(--danger)">
            <Icon name="error" size={36} />
          </Hex>
          <h1 id="entrega-titulo">No se pudo preparar la entrega</h1>
          <p className="delivery-lead">{step.error} No se mandó nada a MIeL.</p>
          <div className="actions">
            <button type="button" className="btn btn-primary" onClick={() => dispatch({ type: 'volver' })}>
              Volver a la confirmación
            </button>
            <button type="button" className="btn btn-ghost" onClick={close}>
              Cerrar
            </button>
          </div>
        </div>
      )}
    </dialog>
  )
}

/** Lo que dice el proceso principal, sin el "Error invoking remote method…" que agrega Electron. */
function ipcMessage(err: unknown): string {
  const text = err instanceof Error ? err.message : String(err)
  return text.replace(/^Error invoking remote method '[^']+': (Error: )?/, '')
}

/** Con el modo simulación prendido, todo el diálogo lo dice: nada de lo que pasa llega a MIeL. */
function SimulationBanner() {
  return (
    <p className="delivery-sim">
      <Icon name="science" />
      Modo simulación: nada de esto llega a MIeL
    </p>
  )
}

/** "Desactivar el modo simulación", en el comprobante simulado: la próxima entrega ya sale de verdad. */
function TurnOffSimulation({ onOff }: { onOff: () => void }) {
  const [done, setDone] = useState<string | null>(null)
  if (done) {
    return (
      <p className="hint delivery-foot-hint" role="status">
        {done}
      </p>
    )
  }
  // Al apagarlo, `onOff` saca la franja del diálogo: ya no está en simulación.
  const turnOff = () =>
    window.app.entregas.setSimulation(false).then(
      () => {
        setDone('Listo: la próxima entrega se envía a MIeL.')
        onOff()
      },
      (err: unknown) => setDone(`No se pudo desactivar: ${ipcMessage(err)}. Probá desde Cuenta.`)
    )
  return (
    <button type="button" className="btn btn-ghost" onClick={() => void turnOff()}>
      Desactivar el modo simulación
    </button>
  )
}

function Steps({ current }: { current: number }) {
  return (
    <ol className="delivery-steps" aria-label="Pasos de la entrega">
      {STEPS.map((step, i) => (
        <li key={step} aria-current={i === current ? 'step' : undefined}>
          <Hex size={22} background={i === current ? 'var(--brand-ink)' : 'var(--neutral-soft)'} color={i === current ? 'var(--on-brand)' : 'var(--text-2)'}>
            {i + 1}
          </Hex>
          {step}
        </li>
      ))}
    </ol>
  )
}

/** Paso 1: el archivo, arrastrado o elegido, revisado junto con la práctica. */
function FileStep({
  materia,
  practica,
  vence,
  file,
  onFile,
  reading,
  error,
  blocked,
  onContinue,
  onCancel
}: {
  materia: MateriaDetalle
  practica: PracticaDeMateria
  vence: string | null
  file: File | null
  onFile: (file: File | null) => void
  reading: boolean
  /** Lo que salió mal al leer el formulario de MIeL. */
  error: string | null
  /** Por qué no se puede pedir nada a MIeL ahora, según el freno. */
  blocked: string | null
  onContinue: () => void
  onCancel: () => void
}) {
  const [over, setOver] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const now = useNow()
  const notes = practiceNotes(practica)
  const formato = practicaFormato(materia, practica.id)
  const fileError = file && fileProblem(file.size)
  const ready = file !== null && !fileError

  const drop = (e: DragEvent) => {
    e.preventDefault()
    setOver(false)
    const dropped = e.dataTransfer.files
    const why = dropProblem(dropped.length, e.dataTransfer.items[0]?.webkitGetAsEntry()?.isDirectory ?? false)
    setProblem(why)
    if (!why && dropped[0]) onFile(dropped[0])
  }

  return (
    <>
      <div className="delivery-body">
        {vence && (
          <p className="dates">
            <span className={`tag tag-${URGENCY_TONE[urgency(vence, now)]}`}>
              <Icon name="timer" />
              {countdown(vence, now)}
            </span>
            {urgency(vence, now) === 'past' ? 'Venció el' : 'Vence el'} {longDate(vence)}
          </p>
        )}

        {notes.grupal && (
          <p className="notice notice-info">
            <Icon name="group" />
            {notes.grupal}
          </p>
        )}
        {notes.previa && (
          <p className="notice notice-warn">
            <Icon name="history" />
            {notes.previa}
          </p>
        )}

        {file ? (
          <div>
            <div className={fileError ? 'delivery-file delivery-file-error' : 'delivery-file'}>
              <Icon name="description" size={28} style={{ color: fileError ? 'var(--danger)' : 'var(--brand)' }} />
              <div className="delivery-what">
                <strong>{file.name}</strong>
                <p className="hint">{fileSize(file.size)}</p>
              </div>
              {fileError ? (
                <span className="tag tag-danger">
                  <Icon name="block" />
                  No se puede entregar
                </span>
              ) : (
                <span className="tag tag-ok">
                  <Icon name="check_circle" />
                  Listo para entregar
                </span>
              )}
              <button type="button" className="btn btn-ghost btn-small" disabled={reading} onClick={() => onFile(null)}>
                Cambiar
              </button>
            </div>
            {fileError && (
              <p className="delivery-error" role="alert">
                <Icon name="error" size={18} />
                {fileError}
              </p>
            )}
          </div>
        ) : (
          <div
            className={over ? 'drop drop-over' : 'drop'}
            onDragOver={(e) => {
              e.preventDefault()
              setOver(true)
            }}
            // Pasar sobre un hijo de la zona también dispara dragleave: solo cuenta salir de la zona.
            onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node) && setOver(false)}
            onDrop={drop}
          >
            <Hex size={52} background="var(--brand-soft)" color="var(--brand-ink)">
              <Icon name="upload_file" size={26} />
            </Hex>
            <p className="drop-title">Arrastrá el archivo acá</p>
            <p className="hint">o</p>
            <label className="btn btn-secondary drop-pick">
              Elegir archivo
              <input
                type="file"
                aria-label="Elegir archivo para entregar"
                onChange={(e) => {
                  setProblem(null)
                  onFile(e.target.files?.[0] ?? null)
                }}
              />
            </label>
            <p className="hint">
              Un solo archivo de hasta 40 MB.{formato ? ` Formato pedido en tu recordatorio: ${formato}.` : ''}
            </p>
          </div>
        )}

        {blocked && (
          <p className="notice notice-warn" role="status">
            <Icon name="front_hand" />
            {blocked}
          </p>
        )}
        {(problem || error) && (
          <p className="notice notice-error" role="alert">
            <Icon name="error" />
            {problem ?? error}
          </p>
        )}
      </div>

      <footer className="delivery-foot">
        {!ready && <p className="hint delivery-foot-hint">Continuar se habilita con un archivo listo para entregar.</p>}
        <button type="button" className="btn btn-ghost" onClick={onCancel}>
          Cancelar
        </button>
        <button type="button" className="btn btn-primary" disabled={!ready || reading || blocked !== null} onClick={onContinue}>
          {reading ? 'Leyendo MIeL…' : 'Continuar'}
        </button>
      </footer>
    </>
  )
}

/** Paso 2: todo lo que se va a mandar, con el docente, el grupo y el mensaje para elegir. */
function ConfirmStep({
  materia,
  practica,
  vence,
  file,
  form,
  docente,
  setDocente,
  grupo,
  setGrupo,
  mensaje,
  setMensaje,
  onBack,
  onCancel,
  simulada,
  onConfirm
}: {
  materia: MateriaDetalle
  practica: PracticaDeMateria
  vence: string | null
  file: File
  form: FormularioDeEntrega
  /** `null` mientras se pregunta: hasta saberlo no se puede confirmar. */
  simulada: boolean | null
  docente: string
  setDocente: (id: string) => void
  grupo: string
  setGrupo: (id: string) => void
  mensaje: string
  setMensaje: (text: string) => void
  onBack: () => void
  onCancel: () => void
  onConfirm: () => void
}) {
  return (
    <>
      <div className="delivery-body">
        <dl className="delivery-sum">
          <dt>Materia</dt>
          <dd>{materia.nombre}</dd>
          <dt>Práctica</dt>
          <dd>
            <strong>{practica.nombre}</strong>
            {vence && <span className="hint delivery-line">Vence el {longDate(vence)}</span>}
          </dd>
          <dt>
            <label htmlFor="entrega-docente">Docente que la recibe</label>
          </dt>
          <dd>
            <Choice id="entrega-docente" options={form.docentes} value={docente} onChange={setDocente} />
          </dd>
          {form.grupal && (
            <>
              <dt>
                <label htmlFor="entrega-grupo">Grupo</label>
              </dt>
              <dd>
                <Choice id="entrega-grupo" options={groupChoices(form)} value={grupo} onChange={setGrupo} />
              </dd>
            </>
          )}
          <dt>Archivo</dt>
          <dd className="dates">
            <Icon name="description" style={{ color: 'var(--brand)' }} />
            {file.name} <span className="hint">{fileSize(file.size)}</span>
          </dd>
          <dt>Número de entrega</dt>
          <dd>{deliveryNumber(practica)}</dd>
        </dl>

        <label className="field">
          <span>
            Mensaje para el docente <span className="hint">(opcional)</span>
          </span>
          <textarea className="input delivery-message" rows={3} maxLength={MAX_MENSAJE} value={mensaje} onChange={(e) => setMensaje(e.target.value)} />
        </label>

        <p className="notice notice-warn">
          <Icon name="undo" />
          <span>
            Después de confirmar vas a tener <strong>{UNDO_SECONDS} segundos para deshacer</strong>.{' '}
            {simulada ? 'Pasado ese tiempo, se simula el envío: no llega nada a MIeL.' : 'Pasado ese tiempo, se envía a MIeL.'}
          </span>
        </p>
      </div>

      <footer className="delivery-foot">
        <button type="button" className="btn btn-ghost" onClick={onBack}>
          <Icon name="arrow_back" />
          Cambiar archivo
        </button>
        <button type="button" className="btn btn-secondary" onClick={onCancel}>
          Cancelar
        </button>
        <button type="button" className="btn btn-primary" disabled={simulada === null} onClick={onConfirm}>
          <Icon name="send" />
          Confirmar entrega
        </button>
      </footer>
    </>
  )
}

/** Una sola opción se muestra como texto; varias, como desplegable. */
function Choice({ id, options, value, onChange }: { id: string; options: OpcionDeEntrega[]; value: string; onChange: (id: string) => void }) {
  if (options.length === 1) return <span id={id}>{optionName(options[0]!)}</span>
  return (
    <select id={id} className="input" value={value} onChange={(e) => onChange(e.target.value)}>
      {options.map((o) => (
        <option key={o.id} value={o.id}>
          {optionName(o)}
        </option>
      ))}
    </select>
  )
}

/**
 * Los 10 segundos para deshacer. Se cancela con "Deshacer" o Esc, si salta el freno o si se
 * esconde o minimiza la ventana: durante la cuenta no se manda nada a MIeL.
 */
function Countdown({
  startedAt,
  file,
  practica,
  grupo,
  stopped,
  dispatch
}: {
  startedAt: number
  file: File
  practica: PracticaDeMateria
  grupo: string | undefined
  /** El freno no deja pedir nada a MIeL. */
  stopped: boolean
  dispatch: Dispatch<DeliveryEvent>
}) {
  const [now, setNow] = useState(() => performance.now())
  const left = secondsLeft(startedAt, now)

  useEffect(() => {
    const timer = setInterval(() => {
      const at = performance.now()
      setNow(at)
      dispatch({ type: 'tick', at })
    }, 200)
    return () => clearInterval(timer)
  }, [dispatch])

  useEffect(() => {
    if (stopped) dispatch({ type: 'deshacer', motivo: 'Saltó el freno de emergencia, así que se canceló.' })
  }, [stopped, dispatch])

  useEffect(() => window.app.entregas.onWindowAway(() => dispatch({ type: 'deshacer', motivo: 'Escondiste la ventana, así que se canceló.' })), [dispatch])

  return (
    <div className="delivery-center">
      <h1 id="entrega-titulo">Tu entrega sale en</h1>
      <div className="hex delivery-count" aria-hidden="true">
        <span className="delivery-count-big">{left}</span>
        <span className="delivery-count-sub">segundos</span>
      </div>
      <p className="sr-only" aria-live="polite">
        {left === 1 ? 'Queda 1 segundo' : 'Quedan ' + left + ' segundos'}
      </p>
      <div className="delivery-bar" role="progressbar" aria-label="Tiempo para deshacer" aria-valuemin={0} aria-valuemax={UNDO_SECONDS} aria-valuenow={left}>
        <div className="delivery-bar-fill" style={{ width: `${(left / UNDO_SECONDS) * 100}%` }} />
      </div>
      <p className="delivery-lead">
        Se va a entregar <strong>{file.name}</strong> en {practica.nombre}
        {grupo ? `, por el ${grupo}` : ''}.
      </p>
      <button type="button" className="btn delivery-undo" autoFocus onClick={() => dispatch({ type: 'deshacer', motivo: null })}>
        <Icon name="undo" size={26} />
        Deshacer
      </button>
      <p className="hint">También podés apretar Esc. Si no hacés nada, se envía cuando llegue a 0.</p>
    </div>
  )
}
