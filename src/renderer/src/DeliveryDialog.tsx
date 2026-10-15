import { useEffect, useRef, useState, type DragEvent } from 'react'
import { Hex, Icon } from './ui'
import { useNow } from './usePanel'
import { dropProblem, fileSize, type DeliveryTarget } from './view/delivery'
import { URGENCY_TONE } from './view/materias'
import { countdown, longDate, urgency } from './view/time'

const STEPS = ['Archivo', 'Confirmar', 'Enviar']

// shortcut: entregar llega solo a npm run dev y dev:fake; se abre a todos con el envío real, al final de la etapa 3.
export const deliveriesEnabled = import.meta.env.DEV

/** "Entregar práctica": el primer paso, elegir el archivo, arrastrándolo o con "Elegir archivo". */
export function DeliveryDialog({ target, onClose }: { target: DeliveryTarget; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  const [file, setFile] = useState<File | null>(null)
  const [over, setOver] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const now = useNow()

  useEffect(() => ref.current?.showModal(), [])

  const close = () => ref.current?.close()

  const drop = (e: DragEvent) => {
    e.preventDefault()
    setOver(false)
    const dropped = e.dataTransfer.files
    const why = dropProblem(dropped.length, e.dataTransfer.items[0]?.webkitGetAsEntry()?.isDirectory ?? false)
    setProblem(why)
    if (!why && dropped[0]) setFile(dropped[0])
  }

  return (
    <dialog ref={ref} className="delivery" aria-labelledby="entrega-titulo" onClose={onClose}>
      <header className="delivery-head">
        <div className="delivery-what">
          <h1 id="entrega-titulo">Entregar práctica</h1>
          <p className="delivery-practica">{target.practica}</p>
          <p className="hint">{target.materia}</p>
        </div>
        <button type="button" className="btn btn-ghost btn-small rem-icon" aria-label="Cerrar" onClick={close}>
          <Icon name="close" />
        </button>
      </header>

      <ol className="delivery-steps" aria-label="Pasos de la entrega">
        {STEPS.map((step, i) => (
          <li key={step} aria-current={i === 0 ? 'step' : undefined}>
            <Hex size={22} background={i === 0 ? 'var(--brand-ink)' : 'var(--neutral-soft)'} color={i === 0 ? 'var(--on-brand)' : 'var(--text-2)'}>
              {i + 1}
            </Hex>
            {step}
          </li>
        ))}
      </ol>

      <div className="delivery-body">
        {target.vence && (
          <p className="dates">
            <span className={`tag tag-${URGENCY_TONE[urgency(target.vence, now)]}`}>
              <Icon name="timer" />
              {countdown(target.vence, now)}
            </span>
            {urgency(target.vence, now) === 'past' ? 'Venció el' : 'Vence el'} {longDate(target.vence)}
          </p>
        )}

        {file ? (
          <div className="delivery-file">
            <Icon name="description" size={28} style={{ color: 'var(--brand)' }} />
            <div className="delivery-what">
              <strong>{file.name}</strong>
              <p className="hint">{fileSize(file.size)}</p>
            </div>
            <button type="button" className="btn btn-ghost btn-small" onClick={() => setFile(null)}>
              Cambiar
            </button>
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
              <input type="file" aria-label="Elegir archivo para entregar" onChange={(e) => {
                  setProblem(null)
                  setFile(e.target.files?.[0] ?? null)
                }} />
            </label>
            <p className="hint">
              Un solo archivo de hasta 40 MB.{target.formato ? ` Formato pedido en tu recordatorio: ${target.formato}.` : ''}
            </p>
          </div>
        )}

        {problem && (
          <p className="notice notice-error" role="alert">
            <Icon name="error" />
            {problem}
          </p>
        )}
      </div>

      <footer className="delivery-foot">
        <button type="button" className="btn btn-ghost" onClick={close}>
          Cancelar
        </button>
        {/* shortcut: el paso Confirmar todavía no está, así que Continuar sigue apagado; se prende con la revisión del archivo. */}
        <button type="button" className="btn btn-primary" disabled>
          Continuar
        </button>
      </footer>
    </dialog>
  )
}
