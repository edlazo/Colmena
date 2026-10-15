import { useState } from 'react'
import type { NewsItem, PanelData, PendingReminder, ProposedChange, UpcomingDelivery } from '../../shared/panel'
import { useToast } from './Toasts'
import { Hex, Icon } from './ui'
import { useNow, usePanel } from './usePanel'
import { highlightDates, nextDelivery, panelSummary, sourceLabel, whileClosedList, whileClosedVerb } from './view/panel'
import { countdown, dayAndTime, greeting, hexCountdown, longDate, seenAt, shortDate, today, urgency, type Urgency } from './view/time'

const URGENCY_TAG: Record<Urgency, string> = {
  danger: 'tag tag-danger',
  warn: 'tag tag-warn',
  neutral: 'tag tag-neutral',
  past: 'tag tag-neutral'
}

const NEWS_ICON: Record<NewsItem['tipo'], string> = {
  mensaje: 'mail',
  foro: 'forum',
  correccion: 'grading',
  practica: 'assignment_add'
}

const open = (path: string | null) => {
  if (path) void window.app.miel.open(path)
}

/** Panel principal: próximas entregas, recordatorios por verificar y novedades de docentes. */
const DISMISSED_KEY = 'colmena:resumen-cerrado'

export function PanelView() {
  const { data, apply } = usePanel()
  const now = useNow()
  // El "desde" del resumen que se cerró con la ×. Se guarda para que no vuelva al cambiar de
  // pantalla ni al reabrir la app; con un "desde" nuevo, el resumen vuelve a aparecer.
  const [dismissed, setDismissed] = useState(() => localStorage.getItem(DISMISSED_KEY))
  const dismiss = (desde: string) => {
    localStorage.setItem(DISMISSED_KEY, desde)
    setDismissed(desde)
  }

  if (data === null) return null
  const next = nextDelivery(data)

  return (
    <>
      <header className="page-head">
        <div>
          <h1 className="page-title">{greeting(now)}</h1>
          <p className="page-sub">
            {today(now)}. {panelSummary(data, now)}
          </p>
        </div>
      </header>

      {data.mientrasCerrada && data.mientrasCerrada.desde !== dismissed && (
        <section className="panel closed-strip" aria-label="Lo que llegó desde la última vez">
          <Hex background="var(--honey)" color="var(--on-honey)">
            <Icon name="inbox" size={18} />
          </Hex>
          <p className="closed-text">
            {/* Sin "mientras no estabas": lo que llega con la ventana abierta también suma, hasta esconderla de nuevo. */}
            Desde {seenAt(data.mientrasCerrada.desde, now)}, {whileClosedVerb(data.mientrasCerrada)}{' '}
            <strong>{whileClosedList(data.mientrasCerrada)}</strong>.
          </p>
          <button type="button" className="btn btn-ghost btn-small" aria-label="Cerrar el resumen" onClick={() => data.mientrasCerrada && dismiss(data.mientrasCerrada.desde)}>
            <Icon name="close" />
          </button>
        </section>
      )}

      <div className="panel-columns">
        <div className="panel-main">
          {next ? <NextDelivery delivery={next} now={now} /> : <NoDeliveries />}
          {data.proximas.length > 0 && <DeliveryList items={data.proximas} now={now} />}
        </div>

        <div className="panel-side">
          {(data.porVerificar.length > 0 || data.prorrogas.length > 0) && (
            <section aria-labelledby="verificar" className="stack">
              <h2 id="verificar" className="section-title">
                Por verificar
              </h2>
              {data.porVerificar.map((r) => (
                <PendingCard key={r.id} reminder={r} onResult={apply} />
              ))}
              {data.prorrogas.map((c) => (
                <ChangeCard key={c.id} change={c} onResult={apply} />
              ))}
            </section>
          )}
          <NewsList items={data.novedades} now={now} />
        </div>
      </div>
    </>
  )
}

function NextDelivery({ delivery, now }: { delivery: UpcomingDelivery; now: Date }) {
  const { big, small } = hexCountdown(delivery.vence, now)
  return (
    <section className="hero" aria-labelledby="proxima">
      <div className="hex hero-hex" role="img" aria-label={`Faltan ${big}, ${small}`}>
        <span className="hero-sub" aria-hidden="true">
          faltan
        </span>
        <span className="hero-big" aria-hidden="true">
          {big}
        </span>
        <span className="hero-sub" aria-hidden="true">
          {small}
        </span>
      </div>
      <div className="hero-body">
        <p id="proxima" className="hero-label">
          Tu próxima entrega
        </p>
        <h2 className="hero-title">{delivery.titulo}</h2>
        <p className="hint">
          {delivery.materia ?? 'Sin materia'}. Vence el {longDate(delivery.vence)}.
          {delivery.formato && ` Formato: ${delivery.formato}.`}
        </p>
        <div className="actions">
          <StatusTag delivery={delivery} />
        </div>
        {delivery.enlace && (
          <div className="actions">
            <button type="button" className="btn btn-primary" onClick={() => open(delivery.enlace)}>
              <Icon name="open_in_new" />
              Ver en MIeL
            </button>
          </div>
        )}
      </div>
    </section>
  )
}

function NoDeliveries() {
  return (
    <section className="panel empty">
      <Hex size={44} background="var(--brand-soft)" color="var(--brand-ink)">
        <Icon name="event_available" size={24} />
      </Hex>
      <div>
        <h2 className="section-title">No hay entregas próximas</h2>
        <p className="hint">Cuando un docente publique una fecha o cargues un recordatorio, aparece acá con su cuenta regresiva.</p>
      </div>
    </section>
  )
}

function StatusTag({ delivery }: { delivery: UpcomingDelivery }) {
  if (delivery.estado === 'entregado') {
    return (
      <span className="tag tag-ok">
        <Icon name="check_circle" />
        {delivery.entregadaEl ? `Entregada el ${delivery.entregadaEl.slice(8, 10)}/${delivery.entregadaEl.slice(5, 7)}` : 'Entregada'}
      </span>
    )
  }
  if (delivery.estado === 'por_verificar') {
    return (
      <span className="tag tag-warn">
        <Icon name="help" />
        Por verificar
      </span>
    )
  }
  return (
    <span className="tag tag-neutral">
      <Icon name="radio_button_unchecked" />
      Sin entregar
    </span>
  )
}

function DeliveryList({ items, now }: { items: UpcomingDelivery[]; now: Date }) {
  return (
    <section className="panel list" aria-labelledby="entregas">
      <h2 id="entregas" className="section-title list-head">
        Próximas entregas
      </h2>
      <ul>
        {items.map((d) => {
          const { dia, hora } = dayAndTime(d.vence, now)
          const done = d.estado === 'entregado'
          return (
            <li key={d.id} className="row">
              <div className="row-date">
                <span className="hint">{dia}</span>
                <strong>{hora}</strong>
              </div>
              <div className="row-main">
                {d.enlace ? (
                  <button type="button" className="row-title" onClick={() => open(d.enlace)}>
                    {d.titulo}
                  </button>
                ) : (
                  <span className="row-title">{d.titulo}</span>
                )}
                <span className="hint">{d.materia ?? 'Sin materia'}</span>
              </div>
              <StatusTag delivery={d} />
              <span className={done ? 'tag tag-neutral countdown' : `${URGENCY_TAG[urgency(d.vence, now)]} countdown`}>
                <Icon name="timer" />
                {countdown(d.vence, now)}
              </span>
            </li>
          )
        })}
      </ul>
    </section>
  )
}

function useAction(onResult: (data: PanelData) => void) {
  const [busy, setBusy] = useState(false)
  const [failed, setFailed] = useState(false)
  const toast = useToast()
  /** Hace la acción y, si sale bien, lo confirma con un aviso en la app. */
  const run = async (action: () => Promise<PanelData>, done: string) => {
    setBusy(true)
    setFailed(false)
    try {
      onResult(await action())
      toast({ tone: 'ok', text: done })
    } catch {
      setFailed(true)
      setBusy(false)
    }
  }
  return { busy, failed, run }
}

function PendingCard({ reminder, onResult }: { reminder: PendingReminder; onResult: (data: PanelData) => void }) {
  const { busy, failed, run } = useAction(onResult)
  return (
    <article className="panel card" aria-labelledby={`pend-${reminder.id}`}>
      <div className="card-head">
        <span className="tag tag-honey">
          <Icon name="event_upcoming" />
          Fecha detectada
        </span>
        <span className="hint">{sourceLabel(reminder.fuente)}</span>
      </div>
      <div>
        <h3 id={`pend-${reminder.id}`} className="card-title">
          {reminder.titulo}, {shortDate(reminder.vence)}
        </h3>
        {reminder.materia && <p className="hint">{reminder.materia}</p>}
      </div>
      {reminder.fuente && (
        <blockquote className="quote">
          “
          {highlightDates(reminder.fuente.frase).map((part, i) => (part.mark ? <mark key={i}>{part.text}</mark> : <span key={i}>{part.text}</span>))}
          ”
          <button type="button" className="text-link quote-link" onClick={() => open(reminder.fuente?.enlace ?? null)}>
            Ver el original en MIeL
          </button>
        </blockquote>
      )}
      {failed && <p className="hint">No se pudo guardar. Probá de nuevo.</p>}
      <div className="actions">
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void run(() => window.app.reminders.confirm(reminder.id), `Recordatorio confirmado: ${reminder.titulo}.`)}>
          <Icon name="check" />
          Confirmar
        </button>
        <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => void run(() => window.app.reminders.discard(reminder.id), `Recordatorio descartado: ${reminder.titulo}.`)}>
          Descartar
        </button>
      </div>
    </article>
  )
}

function ChangeCard({ change, onResult }: { change: ProposedChange; onResult: (data: PanelData) => void }) {
  const { busy, failed, run } = useAction(onResult)
  return (
    <article className="panel card" aria-labelledby={`chg-${change.id}`}>
      <div className="card-head">
        <span className="tag tag-info">
          <Icon name="update" />
          Posible prórroga
        </span>
      </div>
      <div>
        <h3 id={`chg-${change.id}`} className="card-title">
          {change.titulo}
        </h3>
        {change.materia && <p className="hint">{change.materia}</p>}
      </div>
      <p className="dates">
        <s className="hint">{shortDate(change.vence)}</s>
        <span className="icon" role="img" aria-label="pasa a">
          arrow_forward
        </span>
        <strong>{shortDate(change.propuesta)}</strong>
      </p>
      {change.frase && <p className="hint">“{change.frase}”</p>}
      {failed && <p className="hint">No se pudo guardar. Probá de nuevo.</p>}
      <div className="actions">
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void run(() => window.app.reminders.acceptChange(change.id), `Nueva fecha aceptada: ${change.titulo}, ${shortDate(change.propuesta)}.`)}>
          Aceptar la nueva fecha
        </button>
        <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => void run(() => window.app.reminders.rejectChange(change.id), `Prórroga ignorada: ${change.titulo} sigue el ${shortDate(change.vence)}.`)}>
          Ignorar
        </button>
      </div>
    </article>
  )
}

function NewsList({ items, now }: { items: NewsItem[]; now: Date }) {
  return (
    <section className="panel list" aria-labelledby="novedades">
      <h2 id="novedades" className="section-title list-head">
        Novedades de docentes
      </h2>
      {items.length === 0 ? (
        <p className="hint list-empty">No hay novedades en la última semana.</p>
      ) : (
        <ul>
          {items.map((n) => (
            <li key={n.key} className="row row-top">
              <Icon name={NEWS_ICON[n.tipo]} style={{ color: 'var(--brand)', marginTop: 2 }} />
              <div className="row-main">
                <button type="button" className="row-title" disabled={!n.enlace} onClick={() => open(n.enlace)}>
                  {n.titulo}
                </button>
                <span className="hint">
                  {n.detalle}
                  {n.tipo !== 'practica' && n.materia ? `. ${n.materia}` : ''}
                </span>
              </div>
              <div className="row-when">
                <span className="hint">{seenAt(n.vistoEl, now)}</span>
                {n.nuevo && <span className="tag tag-honey">Nuevo</span>}
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
