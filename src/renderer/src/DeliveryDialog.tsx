import { useEffect, useRef, useState, type DragEvent } from 'react'
import type { MateriaDetalle, PracticaDeMateria } from '../../shared/materias'
import { Hex, Icon } from './ui'
import { useNow } from './usePanel'
import { dropProblem, fileProblem, fileSize, practiceNotes } from './view/delivery'
import { practicaFormato, URGENCY_TONE } from './view/materias'
import { countdown, longDate, urgency } from './view/time'

const STEPS = ['Archivo', 'Confirmar', 'Enviar']

// shortcut: entregar llega solo a npm run dev y dev:fake; se abre a todos con el envío real, al final de la etapa 3.
export const deliveriesEnabled = import.meta.env.DEV

/**
 * "Entregar práctica": el primer paso, elegir el archivo, arrastrándolo o con "Elegir archivo", y
 * revisarlo junto con la práctica. `vence` es el cierre que se muestra, con hora, si se conoce.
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
  const [file, setFile] = useState<File | null>(null)
  const [over, setOver] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const now = useNow()
  const notes = practiceNotes(practica)
  const formato = practicaFormato(materia, practica.id)
  const fileError = file && fileProblem(file.size)
  const ready = file !== null && !fileError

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
          <p className="delivery-practica">{practica.nombre}</p>
          <p className="hint">{materia.nombre}</p>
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
              <button type="button" className="btn btn-ghost btn-small" onClick={() => setFile(null)}>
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
              <input type="file" aria-label="Elegir archivo para entregar" onChange={(e) => {
                  setProblem(null)
                  setFile(e.target.files?.[0] ?? null)
                }} />
            </label>
            <p className="hint">
              Un solo archivo de hasta 40 MB.{formato ? ` Formato pedido en tu recordatorio: ${formato}.` : ''}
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
        {!ready && <p className="hint delivery-foot-hint">Continuar se habilita con un archivo listo para entregar.</p>}
        <button type="button" className="btn btn-ghost" onClick={close}>
          Cancelar
        </button>
        {/* shortcut: el paso Confirmar todavía no está, así que Continuar sigue apagado aunque el archivo esté listo; se prende con ese paso. */}
        <button type="button" className="btn btn-primary" disabled>
          Continuar
        </button>
      </footer>
    </dialog>
  )
}
