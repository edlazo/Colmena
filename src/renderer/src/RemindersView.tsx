import { useEffect, useState, type FormEvent } from 'react'
import type { MateriaDetalle, MateriaResumen, PracticaDeMateria } from '../../shared/materias'
import type { DatosDeRecordatorio, Recordatorio } from '../../shared/reminders'
import { deliveriesEnabled, DeliveryDialog } from './DeliveryDialog'
import { useToast } from './Toasts'
import { Hex, Icon } from './ui'
import { useNow } from './usePanel'
import { sentence } from './view/materias'
import { highlightDates, sourceLabel } from './view/panel'
import { byFilter, canDeliver, canMarkDelivered, deliverIsMain, canRestore, deliveredAction, FILTERS, reminderLine, remaining, STATUS, statusNote, type ReminderFilter } from './view/reminders'
import { longDate, shortDate } from './view/time'

/** Qué se ve a la derecha de la lista: nada, el detalle de uno, o el editor. */
type Side = { mode: 'detalle' | 'editar'; id: number } | { mode: 'nuevo' } | null

/** Todos los recordatorios. Se vuelven a pedir cada vez que el panel avisa que cambiaron los datos. */
export function useReminders(): Recordatorio[] {
  const [list, setList] = useState<Recordatorio[]>([])
  useEffect(() => {
    let active = true
    const load = () => void window.app.reminders.list().then((l) => active && setList(l))
    const unsubscribe = window.app.panel.onChange(load)
    load()
    return () => {
      active = false
      unsubscribe()
    }
  }, [])
  return list
}

/** Recordatorios: la lista con filtros y, al tocar uno, su detalle o el editor a la derecha. */
export function RemindersView({ list }: { list: Recordatorio[] }) {
  const [filter, setFilter] = useState<ReminderFilter>('todos')
  const [side, setSide] = useState<Side>(null)
  const now = useNow()

  const shown = byFilter(list, filter)
  const open = side && side.mode !== 'nuevo' ? list.find((r) => r.id === side.id) : undefined
  const pending = list.filter((r) => r.estado === 'por_verificar').length
  const split = side !== null && (side.mode === 'nuevo' || open !== undefined)

  return (
    <>
      <header className="page-head">
        <div>
          <h1 className="page-title">Recordatorios</h1>
          <p className="page-sub">
            {pending > 0
              ? `${pending === 1 ? 'Hay 1 fecha detectada' : `Hay ${pending} fechas detectadas`} para revisar. Confirmalas para que te avisemos antes del cierre.`
              : 'Te avisamos antes de cada entrega confirmada.'}
          </p>
        </div>
        <button type="button" className="btn btn-primary" onClick={() => setSide({ mode: 'nuevo' })}>
          <Icon name="add" />
          Nuevo recordatorio
        </button>
      </header>

      <div className="actions" role="group" aria-label="Filtrar por estado">
        {FILTERS.map((f) => (
          <button key={f.id} type="button" className={f.id === filter ? 'chip chip-on' : 'chip'} aria-pressed={f.id === filter} onClick={() => setFilter(f.id)}>
            {f.label}
          </button>
        ))}
      </div>

      <div className="reminders">
        {list.length === 0 ? (
          <section className="panel empty reminders-list">
            <Hex size={44} background="var(--brand-soft)" color="var(--brand-ink)">
              <Icon name="alarm" size={24} />
            </Hex>
            <div>
              <h2 className="section-title">Todavía no hay recordatorios</h2>
              <p className="hint">Aparecen cuando un docente publica una fecha de entrega, o cuando cargás uno con Nuevo recordatorio.</p>
            </div>
          </section>
        ) : (
          <section className={split ? 'panel reminders-list' : 'panel reminders-list reminders-list-all'} aria-label="Lista de recordatorios">
            {shown.length === 0 ? (
              <p className="hint tab-empty">No hay recordatorios en este estado.</p>
            ) : (
              <ul className="rows">
                {shown.map((r) => (
                  <ReminderRow
                    key={r.id}
                    reminder={r}
                    selected={open?.id === r.id}
                    onOpen={() => setSide(open?.id === r.id ? null : { mode: 'detalle', id: r.id })}
                    onEdit={() => setSide({ mode: 'editar', id: r.id })}
                  />
                ))}
              </ul>
            )}
          </section>
        )}

        {side?.mode === 'nuevo' && <ReminderEditor key="nuevo" reminder={null} onClose={() => setSide(null)} />}
        {open && side?.mode === 'editar' && <ReminderEditor key={`e${open.id}`} reminder={open} onClose={() => setSide({ mode: 'detalle', id: open.id })} />}
        {open && side?.mode === 'detalle' && (
          <ReminderDetail key={`d${open.id}`} reminder={open} now={now} onEdit={() => setSide({ mode: 'editar', id: open.id })} onClose={() => setSide(null)} />
        )}
      </div>
    </>
  )
}

function StatusTag({ reminder }: { reminder: Recordatorio }) {
  const s = STATUS[reminder.estado]
  return (
    <span className={`tag tag-${s.tone}`}>
      <Icon name={s.icon} fill />
      {s.label}
    </span>
  )
}

/** Hace una acción y la confirma con un aviso en la app; si falla, lo dice. */
function useAction() {
  const toast = useToast()
  const [busy, setBusy] = useState(false)
  const run = async (action: () => Promise<unknown>, done: string) => {
    setBusy(true)
    try {
      await action()
      toast({ tone: 'ok', text: done })
    } catch {
      toast({ tone: 'error', text: 'No se pudo guardar. Probá de nuevo.' })
    } finally {
      setBusy(false)
    }
  }
  return { busy, run }
}

function MarkDelivered({ reminder, className }: { reminder: Recordatorio; className: string }) {
  const { busy, run } = useAction()
  const { label, icon } = deliveredAction(reminder)
  return (
    <button
      type="button"
      className={className}
      disabled={busy}
      onClick={() => void run(() => window.app.reminders.markDelivered(reminder.id), `Marcado como entregado: ${reminder.titulo}.`)}
    >
      <Icon name={icon} />
      {label}
    </button>
  )
}

function ReminderRow({ reminder: r, selected, onOpen, onEdit }: { reminder: Recordatorio; selected: boolean; onOpen: () => void; onEdit: () => void }) {
  return (
    <li className={selected ? 'row rem rem-on' : 'row rem'}>
      <button type="button" className="rem-main" aria-expanded={selected} onClick={onOpen}>
        <Icon name="alarm" style={{ color: 'var(--brand)' }} />
        <span className="row-main">
          <span className="row-title">{r.titulo}</span>
          <span className="hint">{reminderLine(r)}</span>
        </span>
      </button>
      <span className="rem-end">
        <StatusTag reminder={r} />
        {canMarkDelivered(r) && <MarkDelivered reminder={r} className="btn btn-ghost btn-small rem-plain" />}
        <button type="button" className="btn btn-ghost btn-small rem-icon" aria-label={`Editar ${r.titulo}`} onClick={onEdit}>
          <Icon name="edit" />
        </button>
      </span>
    </li>
  )
}

function ReminderDetail({ reminder: r, now, onEdit, onClose }: { reminder: Recordatorio; now: Date; onEdit: () => void; onClose: () => void }) {
  const { busy, run } = useAction()
  const act = (action: () => Promise<unknown>, done: string) => void run(action, done)
  const toast = useToast()
  const [delivering, setDelivering] = useState<{ materia: MateriaDetalle; practica: PracticaDeMateria } | null>(null)
  const deliver = deliveriesEnabled && canDeliver(r)

  // El diálogo necesita el historial de la práctica: si ya tiene entregas y de qué grupo.
  const startDelivery = async () => {
    try {
      const materia = r.comisionId ? await window.app.materias.get(r.comisionId) : null
      const practica = materia?.practicas.find((p) => p.id === r.practicaId)
      if (materia && practica) return setDelivering({ materia, practica })
    } catch {
      // Igual que si no aparece: se avisa abajo.
    }
    toast({ tone: 'error', text: 'No se encontró la práctica para entregar. Probá de nuevo después de la próxima sincronización.' })
  }

  return (
    <section className="panel reminder-side" aria-labelledby="rec-titulo">
      <div className="card-head">
        <StatusTag reminder={r} />
        <span className="hint reminder-note">{statusNote(r)}</span>
        <button type="button" className="btn btn-ghost btn-small rem-icon" aria-label="Cerrar el detalle" onClick={onClose}>
          <Icon name="close" />
        </button>
      </div>

      <div>
        <h2 id="rec-titulo" className="reminder-title">
          {r.titulo}
        </h2>
        <p className="page-sub">{r.materia ?? 'Sin materia'}</p>
      </div>

      <div className="reminder-when">
        <Icon name="event" size={28} style={{ color: 'var(--brand)' }} />
        <div>
          <strong>{sentence(longDate(r.vence))}</strong>
          <p className="hint">{remaining(r.vence, now)}</p>
        </div>
      </div>

      {r.propuesta && (
        <div className="reminder-change">
          <p className="dates">
            <Icon name="update" style={{ color: 'var(--info)' }} />
            <strong>Posible prórroga:</strong>
            <s className="hint">{shortDate(r.vence)}</s>
            <span className="icon" role="img" aria-label="pasa a">
              arrow_forward
            </span>
            <strong>{shortDate(r.propuesta.vence)}</strong>
          </p>
          {r.propuesta.frase && <p className="hint">“{r.propuesta.frase}”</p>}
          <div className="actions">
            <button type="button" className="btn btn-primary btn-small" disabled={busy} onClick={() => act(() => window.app.reminders.acceptChange(r.id), `Nueva fecha aceptada: ${r.titulo}.`)}>
              Aceptar la nueva fecha
            </button>
            <button type="button" className="btn btn-ghost btn-small" disabled={busy} onClick={() => act(() => window.app.reminders.rejectChange(r.id), `Prórroga ignorada: ${r.titulo}.`)}>
              Ignorar
            </button>
          </div>
        </div>
      )}

      {r.fuente && (
        <div className="stack">
          <h3 className="section-title">De dónde salió</h3>
          <p className="dates">
            <Icon name={r.fuente.tipo === 'foro' ? 'forum' : r.fuente.tipo === 'mensaje' ? 'mail' : 'assignment'} style={{ color: 'var(--brand)' }} />
            <span className="reminder-note">{sourceLabel(r.fuente)}</span>
            <button type="button" className="text-link" onClick={() => void window.app.miel.open(r.fuente!.enlace)}>
              Ver el original
            </button>
          </p>
          <blockquote className="quote">
            “{highlightDates(r.fuente.frase).map((part, i) => (part.mark ? <mark key={i}>{part.text}</mark> : <span key={i}>{part.text}</span>))}”
          </blockquote>
        </div>
      )}

      <div className="stack">
        <h3 className="section-title">Lo que entendió Colmena</h3>
        <dl className="reminder-sum">
          <dt>Fecha y hora</dt>
          <dd>{sentence(longDate(r.vence))}</dd>
          <dt>Práctica enlazada</dt>
          <dd>{r.practica ?? 'Ninguna'}</dd>
          <dt>Formato de entrega</dt>
          <dd>{r.formato ?? 'No lo dice'}</dd>
          {r.notas && (
            <>
              <dt>Notas</dt>
              <dd>{r.notas}</dd>
            </>
          )}
          {r.estado === 'confirmado' && (
            <>
              <dt>Avisos</dt>
              <dd>3 días, 1 día y 3 horas antes</dd>
            </>
          )}
        </dl>
      </div>

      <div className="actions">
        {r.estado === 'por_verificar' && (
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => act(() => window.app.reminders.confirm(r.id), `Recordatorio confirmado: ${r.titulo}.`)}>
            <Icon name="check" />
            Confirmar
          </button>
        )}
        {deliver && (
          <button type="button" className={deliverIsMain(r) ? 'btn btn-primary' : 'btn btn-secondary'} onClick={() => void startDelivery()}>
            <Icon name="upload_file" />
            Entregar
          </button>
        )}
        {canMarkDelivered(r) && <MarkDelivered reminder={r} className={deliver ? 'btn btn-secondary' : 'btn btn-primary'} />}
        {canRestore(r) && (
          <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => act(() => window.app.reminders.restore(r.id), `Recordatorio activo de nuevo: ${r.titulo}.`)}>
            <Icon name="undo" />
            Volver a activar
          </button>
        )}
        {r.estado !== 'descartado' && (
          <button type="button" className="btn btn-secondary" onClick={onEdit}>
            <Icon name="edit" />
            Editar
          </button>
        )}
        {r.estado !== 'entregado' && r.estado !== 'descartado' && (
          <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => act(() => window.app.reminders.discard(r.id), `Recordatorio descartado: ${r.titulo}.`)}>
            Descartar
          </button>
        )}
      </div>

      {delivering && (
        <DeliveryDialog materia={delivering.materia} practica={delivering.practica} vence={r.vence} onClose={() => setDelivering(null)}
        />
      )}
    </section>
  )
}

/** Crea uno nuevo (`reminder` en null) o edita uno que ya está. */
function ReminderEditor({ reminder: r, onClose }: { reminder: Recordatorio | null; onClose: () => void }) {
  const [materias, setMaterias] = useState<MateriaResumen[]>([])
  const [failed, setFailed] = useState(false)
  const [busy, setBusy] = useState(false)
  const toast = useToast()

  useEffect(() => {
    if (r === null) void window.app.materias.list().then(setMaterias)
  }, [r])

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const value = (name: string) => String(form.get(name) ?? '').trim() || null
    const datos: DatosDeRecordatorio = {
      titulo: value('titulo') ?? '',
      vence: `${value('fecha')}T${value('hora') ?? '23:59'}`,
      comisionId: value('materia'),
      formato: value('formato'),
      notas: value('notas')
    }
    setBusy(true)
    setFailed(false)
    try {
      if (r) await window.app.reminders.edit(r.id, datos)
      else await window.app.reminders.create(datos)
      toast({ tone: 'ok', text: r ? `Recordatorio guardado: ${datos.titulo}.` : `Recordatorio creado: ${datos.titulo}.` })
      onClose()
    } catch {
      setFailed(true)
      setBusy(false)
    }
  }

  return (
    <section className="panel reminder-side" aria-labelledby="editor-titulo">
      <div className="card-head">
        <h2 id="editor-titulo" className="reminder-title reminder-note">
          {r ? 'Editar recordatorio' : 'Nuevo recordatorio'}
        </h2>
        <button type="button" className="btn btn-ghost btn-small rem-icon" aria-label="Cerrar el editor" onClick={onClose}>
          <Icon name="close" />
        </button>
      </div>
      {r?.estado === 'por_verificar' && (
        <p className="hint">
          <StatusTag reminder={r} /> Al guardar queda confirmado.
        </p>
      )}

      <form className="stack" onSubmit={(e) => void submit(e)}>
        <label className="field">
          Título
          <input className="input" name="titulo" required maxLength={500} defaultValue={r?.titulo} />
        </label>
        <div className="reminder-pair">
          <label className="field">
            Fecha
            <input className="input" name="fecha" type="date" required defaultValue={r?.vence.slice(0, 10)} />
          </label>
          <label className="field">
            Hora
            <input className="input" name="hora" type="time" defaultValue={r?.vence.slice(11, 16) ?? '23:59'} />
          </label>
        </div>
        {r ? (
          <p className="hint">Materia: {r.materia ?? 'sin materia'}</p>
        ) : (
          <label className="field">
            Materia
            <select className="input" name="materia" defaultValue="">
              <option value="">Sin materia</option>
              {materias.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.nombre}
                </option>
              ))}
            </select>
          </label>
        )}
        <label className="field">
          Formato de entrega
          <input className="input" name="formato" maxLength={500} defaultValue={r?.formato ?? ''} aria-describedby="formato-ayuda" />
          <span id="formato-ayuda" className="hint">
            Por ejemplo “PDF” o “.zip con el código”.
          </span>
        </label>
        <label className="field">
          Notas
          <textarea className="input" name="notas" rows={3} maxLength={500} defaultValue={r?.notas ?? ''} />
        </label>
        {failed && (
          <p className="notice notice-error" role="alert">
            <Icon name="error" />
            <span>No se pudo guardar. Revisá el título y la fecha.</span>
          </p>
        )}
        <div className="actions">
          <button type="submit" className="btn btn-primary" disabled={busy}>
            <Icon name="check" />
            {r ? 'Guardar' : 'Crear recordatorio'}
          </button>
          <button type="button" className="btn btn-ghost" onClick={onClose}>
            Cancelar
          </button>
        </div>
      </form>
    </section>
  )
}
