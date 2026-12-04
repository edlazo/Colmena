import { useEffect, useState } from 'react'
import type { MateriaDetalle, MateriaResumen, PracticaDeMateria } from '../../shared/materias'
import type { ReminderStatus } from '../../shared/panel'
import { Hex, Icon } from './ui'
import { useNow } from './usePanel'
import { DeliveryDialog } from './DeliveryDialog'
import { MessageDialog, type MessageTarget } from './MessageDialog'
import { MaterialTab } from './MaterialView'
import { calendar, counting, deadline, docente, grupo, hasDelivery, inOrder, isStamp, personName, postedAt, practicaLine, practicaStatus, sentence, URGENCY_TONE, type Tone } from './view/materias'
import { countdown, dayAndTime, hexCountdown, longDate, urgency } from './view/time'

type Tab = 'practicas' | 'mensajes' | 'foros' | 'calendario' | 'material'

// Material no lleva número: al terminar la primera bajada todo queda sin ver y parecería una novedad.
const TABS: { id: Tab; label: string }[] = [
  { id: 'practicas', label: 'Prácticas' },
  { id: 'mensajes', label: 'Mensajes' },
  { id: 'foros', label: 'Foros' },
  { id: 'calendario', label: 'Calendario' },
  { id: 'material', label: 'Material' }
]

const REMINDER_TAG: Record<ReminderStatus, { tone: Tone; icon: string; label: string }> = {
  por_verificar: { tone: 'warn', icon: 'help', label: 'Por verificar' },
  confirmado: { tone: 'neutral', icon: 'alarm_on', label: 'Recordatorio confirmado' },
  entregado: { tone: 'ok', icon: 'check_circle', label: 'Entregado' },
  vencido: { tone: 'danger', icon: 'event_busy', label: 'Vencido' },
  descartado: { tone: 'neutral', icon: 'close', label: 'Descartado' }
}

const open = (path: string) => void window.app.miel.open(path)

/** Materias: la lista de las seguidas, todo lo guardado de la elegida y el detalle de sus prácticas. Cuáles seguir se elige en Cuenta. */
export function MateriasView() {
  const [list, setList] = useState<MateriaResumen[] | null>(null)
  const [selected, setSelected] = useState<string | null>(null)
  const [detail, setDetail] = useState<MateriaDetalle | null>(null)
  const [practica, setPractica] = useState<string | null>(null)
  const [version, setVersion] = useState(0)

  useEffect(() => {
    let active = true
    const load = () => {
      void window.app.materias.list().then((l) => active && setList(l))
      setVersion((v) => v + 1)
    }
    const unsubscribe = window.app.materias.onChange(load)
    load()
    return () => {
      active = false
      unsubscribe()
    }
  }, [])

  const seguidas = list?.filter((m) => m.seguida) ?? []
  // La primera, hasta que se elija otra.
  const current = seguidas.find((m) => m.id === selected)?.id ?? seguidas[0]?.id ?? null

  useEffect(() => {
    if (current === null) return
    let active = true
    void window.app.materias.get(current).then((d) => active && setDetail(d))
    return () => {
      active = false
    }
  }, [current, version])

  if (list === null) return null
  if (seguidas.length === 0) return <NoMaterias any={list.length > 0} />

  const pick = (id: string) => {
    setSelected(id)
    setPractica(null)
  }

  const shown = detail?.id === current ? detail : null
  const practicaShown = shown?.practicas.find((p) => p.id === practica)
  if (shown && practicaShown) return <PracticaView materia={shown} practica={practicaShown} onBack={() => setPractica(null)} />

  return (
    <div className="materias">
      <h1 className="sr-only">Materias</h1>
      <nav aria-label="Materias seguidas" className="panel subj-list">
        {seguidas.map((m) => (
          <SubjectLink key={m.id} materia={m} current={m.id === current} onPick={pick} />
        ))}
      </nav>

      {shown && <MateriaPanel key={shown.id} materia={shown} onPractica={setPractica} />}
    </div>
  )
}

function NoMaterias({ any }: { any: boolean }) {
  return (
    <>
      <h1 className="page-title">Materias</h1>
      <section className="panel empty">
        <Hex size={44} background="var(--brand-soft)" color="var(--brand-ink)">
          <Icon name="menu_book" size={24} />
        </Hex>
        <div>
          <h2 className="section-title">{any ? 'No seguís ninguna materia' : 'Todavía no hay materias'}</h2>
          <p className="hint">{any ? 'Elegí en Cuenta cuáles lee la app.' : 'Aparecen después de la primera sincronización con MIeL.'}</p>
        </div>
      </section>
    </>
  )
}

function SubjectLink({ materia, current, onPick }: { materia: MateriaResumen; current: boolean; onPick: (id: string) => void }) {
  return (
    <button type="button" className="subj" aria-current={current ? 'true' : undefined} onClick={() => onPick(materia.id)}>
      <span className="subj-name">{materia.nombre}</span>
      {materia.pendientes > 0 && (
        <span className="tag tag-honey" aria-label={`${materia.pendientes} entregas por delante`}>
          {materia.pendientes}
        </span>
      )}
    </button>
  )
}

function MateriaPanel({ materia, onPractica }: { materia: MateriaDetalle; onPractica: (id: string) => void }) {
  const [tab, setTab] = useState<Tab>('practicas')
  const now = useNow()

  return (
    <section className="materia" aria-labelledby="materia">
      <header>
        <h2 id="materia" className="page-title">
          {materia.nombre}
        </h2>
        <p className="page-sub">{docente(materia) ?? `Comisión ${materia.comision}`}</p>
      </header>

      <div className="tabs" role="tablist" aria-label="Secciones de la materia">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            id={`tab-${t.id}`}
            aria-selected={t.id === tab}
            aria-controls={`panel-${t.id}`}
            className="tab"
            onClick={() => setTab(t.id)}
          >
            {t.label}
          </button>
        ))}
      </div>

      <div role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`} className={tab === 'practicas' ? 'tabpanel' : 'tabpanel panel'}>
        {tab === 'practicas' && <PracticasTab practicas={materia.practicas} now={now} onPick={onPractica} />}
        {tab === 'mensajes' && <MensajesTab materia={materia} now={now} />}
        {tab === 'foros' && <ForosTab materia={materia} now={now} />}
        {tab === 'calendario' && <CalendarioTab materia={materia} now={now} />}
        {tab === 'material' && <MaterialTab materiaId={materia.id} />}
      </div>
    </section>
  )
}

function Empty({ children }: { children: string }) {
  return <p className="hint tab-empty">{children}</p>
}

function StatusTag({ tone, icon, label }: { tone: Tone; icon: string; label: string }) {
  return (
    <span className={`tag tag-${tone}`}>
      <Icon name={icon} />
      {label}
    </span>
  )
}

function PracticasTab({ practicas, now, onPick }: { practicas: PracticaDeMateria[]; now: Date; onPick: (id: string) => void }) {
  if (practicas.length === 0) return <p className="panel hint tab-empty">Todavía no hay prácticas publicadas.</p>
  return (
    <ul className="practica-cards">
      {practicas.map((p) => (
        <li key={p.id}>
          <button type="button" className="panel practica-card" onClick={() => onPick(p.id)}>
            <Icon name="assignment" style={{ color: 'var(--brand)' }} />
            <span className="row-main">
              <span className="practica-card-title">{p.nombre}</span>
              <span className="hint">{practicaLine(p)}</span>
            </span>
            <StatusTag {...practicaStatus(p, now)} />
            {counting(p, now) && (
              <span className={`tag tag-${URGENCY_TONE[urgency(p.vencimiento, now)]}`}>
                <Icon name="schedule" />
                {countdown(p.vencimiento, now)}
              </span>
            )}
          </button>
        </li>
      ))}
    </ul>
  )
}

function MensajesTab({ materia, now }: { materia: MateriaDetalle; now: Date }) {
  const mensajes = materia.mensajes
  const [selected, setSelected] = useState(mensajes[0]?.id ?? null)
  const [writing, setWriting] = useState<MessageTarget | null>(null)
  const m = mensajes.find((x) => x.id === selected) ?? mensajes[0]

  return (
    <>
      <div className="mail-bar">
        <p className="hint">Solo se guardan los mensajes de docentes.</p>
        <button type="button" className="btn btn-secondary btn-small" onClick={() => setWriting({ tipo: 'nuevo' })}>
          <Icon name="edit" />
          Redactar
        </button>
      </div>
      {!m ? (
        <Empty>No hay mensajes de docentes.</Empty>
      ) : (
        <div className="mail">
          <ul className="rows mail-list">
            {mensajes.map((x) => (
              <li key={x.id}>
                <button type="button" className="row row-button" aria-current={x.id === m.id ? 'true' : undefined} onClick={() => setSelected(x.id)}>
                  <span className="row-main">
                    <span className="row-title">{x.asunto}</span>
                    <span className="hint">
                      {personName(x.remitente)}. {postedAt(x.fecha, now)}
                    </span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <article className="mail-read" aria-labelledby="mensaje">
            <h3 id="mensaje">{m.asunto}</h3>
            <p className="hint">
              De {personName(m.remitente)}
              {m.rol ? `, ${m.rol}` : ''}. {postedAt(m.fecha, now)}.
            </p>
            {m.texto ? (
              <div className="mail-text">
                {m.texto.split(/\n\s*\n/).map((para, i) => (
                  <p key={i}>{para}</p>
                ))}
              </div>
            ) : (
              <p className="hint">La app todavía no abrió este mensaje. Se ve completo en MIeL.</p>
            )}
            <div className="mail-foot">
              <button type="button" className="btn btn-primary" onClick={() => setWriting({ tipo: 'respuesta', mensaje: m })}>
                <Icon name="reply" />
                Responder
              </button>
              <button type="button" className="btn btn-ghost" onClick={() => open(m.enlace)}>
                <Icon name="open_in_new" />
                Ver en MIeL
              </button>
            </div>
          </article>
        </div>
      )}
      {writing && <MessageDialog materia={materia} target={writing} onClose={() => setWriting(null)} />}
    </>
  )
}

function ForosTab({ materia, now }: { materia: MateriaDetalle; now: Date }) {
  return (
    <>
      <p className="hint tab-note">Solo se guardan las publicaciones de docentes. Las de alumnos se ven en MIeL.</p>
      {materia.publicaciones.length === 0 ? (
        <Empty>No hay publicaciones de docentes.</Empty>
      ) : (
        <ul className="rows">
          {materia.publicaciones.map((p) => (
            <li key={p.id}>
              <button type="button" className="row row-button row-top" onClick={() => open(p.enlace)}>
                <Icon name="forum" style={{ color: 'var(--brand)', marginTop: 2 }} />
                <span className="row-main">
                  <span className="row-title">{p.tema}</span>
                  <span className="hint">
                    {personName(p.autor)}. {postedAt(p.fecha, now)}
                  </span>
                  <span className="post-text">{p.texto}</span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  )
}

function CalendarioTab({ materia, now }: { materia: MateriaDetalle; now: Date }) {
  const items = calendar(materia.eventos, materia.recordatorios)
  if (items.length === 0) return <Empty>No hay fechas en el calendario de la materia.</Empty>
  return (
    <ul className="rows">
      {items.map((item, i) => {
        const { dia, hora } = dayAndTime(item.fecha, now)
        return (
          <li key={i} className="row">
            <div className="row-date">
              <span className="hint">{dia}</span>
              {isStamp(item.fecha) && <strong>{hora}</strong>}
            </div>
            <div className="row-main">
              <span className="row-title">{item.titulo}</span>
              <span className="hint">{item.tipo === 'evento' ? item.detalle : 'Recordatorio'}</span>
            </div>
            {item.tipo === 'recordatorio' && <StatusTag {...REMINDER_TAG[item.estado]} />}
          </li>
        )
      })}
    </ul>
  )
}

function PracticaView({ materia, practica: p, onBack }: { materia: MateriaDetalle; practica: PracticaDeMateria; onBack: () => void }) {
  const now = useNow()
  const status = practicaStatus(p, now)
  const team = grupo(p.historial)
  const pasos = inOrder(p.historial)
  const [delivering, setDelivering] = useState(false)

  return (
    <div className="practica">
      <button type="button" className="text-link back-link" onClick={onBack}>
        <Icon name="arrow_back" size={18} />
        {materia.nombre}
      </button>

      <section className="practica-hero" aria-labelledby="practica">
        {counting(p, now) ? (
          <CountdownHex vence={p.vencimiento} now={now} />
        ) : (
          <Hex size={72} background="var(--surface)" color="var(--brand-ink)">
            <Icon name={status.icon} size={32} />
          </Hex>
        )}
        <div className="practica-body">
          <h1 id="practica" className="page-title">
            {p.nombre}
          </h1>
          <p className="hint">
            {[p.unidad, deadline(p, now)].filter(Boolean).join('. ')}.
          </p>
          <div className="actions">
            <StatusTag {...status} />
            {team && <StatusTag tone="info" icon="group" label={team} />}
            {p.tipo && <StatusTag tone="neutral" icon="assignment" label={p.tipo} />}
          </div>
          <div className="actions">
            {/* Con una entrega hecha, una nueva suma una 2.ª entrega que no se borra: no va como acción principal. */}
            <button type="button" className={hasDelivery(p) ? 'btn btn-secondary' : 'btn btn-primary'} onClick={() => setDelivering(true)}>
              <Icon name="upload_file" />
              Entregar
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => open(p.enlace)}>
              <Icon name="open_in_new" />
              Ver en MIeL
            </button>
          </div>
        </div>
      </section>

      {delivering && (
        <DeliveryDialog
          materia={materia}
          practica={p}
          vence={isStamp(p.vencimiento) ? p.vencimiento : null}
          onClose={() => setDelivering(false)}
        />
      )}

      <section className="panel practica-history" aria-labelledby="historial">
        <h2 id="historial" className="section-title">
          Historial
        </h2>
        {pasos.length === 0 && !isStamp(p.vencimiento) ? (
          <p className="hint">Todavía no hay entregas ni correcciones.</p>
        ) : (
          <ol className="steps">
            {pasos.map((paso, i) =>
              paso.tipo === 'entrega' ? (
                <li key={i} className="step">
                  <Hex background="var(--brand-ink)" color="var(--on-brand)">
                    <Icon name="upload_file" size={16} />
                  </Hex>
                  <div className="step-body">
                    <h3>{paso.numero ? `${paso.numero}.ª entrega` : 'Entrega'}</h3>
                    <p className="hint">{isStamp(paso.fecha) ? sentence(longDate(paso.fecha)) : paso.fecha}</p>
                    {paso.archivo && (
                      <p className="step-file">
                        <Icon name="description" size={18} style={{ color: 'var(--brand)' }} />
                        {paso.archivo}
                      </p>
                    )}
                    {paso.mensaje && <blockquote className="step-quote">“{paso.mensaje}”</blockquote>}
                  </div>
                </li>
              ) : (
                <li key={i} className="step">
                  <Hex background="var(--info-soft)" color="var(--info)">
                    <Icon name="grading" size={16} />
                  </Hex>
                  <div className="step-body">
                    <h3>
                      Corrección{paso.estado ? `: ${sentence(paso.estado)}` : ''}
                      {paso.nota ? `, nota ${paso.nota}` : ''}
                    </h3>
                    <p className="hint">
                      {isStamp(paso.fecha) ? sentence(longDate(paso.fecha)) : paso.fecha}
                      {paso.corrector ? `. ${personName(paso.corrector)}` : ''}
                    </p>
                    {paso.observaciones && <blockquote className="step-quote">“{paso.observaciones}”</blockquote>}
                  </div>
                </li>
              )
            )}
            {isStamp(p.vencimiento) && (
              <li className="step">
                <Hex background="var(--honey)" color="var(--on-honey)">
                  <Icon name="flag" size={16} />
                </Hex>
                <div className="step-body">
                  <h3>Cierre</h3>
                  <p className="hint">{sentence(longDate(p.vencimiento))}</p>
                </div>
              </li>
            )}
          </ol>
        )}
      </section>
    </div>
  )
}

function CountdownHex({ vence, now }: { vence: string; now: Date }) {
  const { big, small } = hexCountdown(vence, now)
  return (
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
  )
}
