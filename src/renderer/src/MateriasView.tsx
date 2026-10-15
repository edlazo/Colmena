import { useEffect, useState } from 'react'
import type { MateriaDetalle, MateriaResumen, MensajeDeMateria, PracticaDeMateria } from '../../shared/materias'
import type { ReminderStatus } from '../../shared/panel'
import { Hex, Icon } from './ui'
import { useNow } from './usePanel'
import { calendar, counting, deadline, grupo, inOrder, isStamp, personName, postedAt, practicaLine, practicaStatus, sentence, type Tone } from './view/materias'
import { countdown, dayAndTime, hexCountdown, longDate, urgency, type Urgency } from './view/time'

type Tab = 'practicas' | 'mensajes' | 'foros' | 'calendario'

const TABS: { id: Tab; label: string }[] = [
  { id: 'practicas', label: 'Prácticas' },
  { id: 'mensajes', label: 'Mensajes' },
  { id: 'foros', label: 'Foros' },
  { id: 'calendario', label: 'Calendario' }
]

const REMINDER_TAG: Record<ReminderStatus, { tone: Tone; icon: string; label: string }> = {
  por_verificar: { tone: 'warn', icon: 'help', label: 'Por verificar' },
  confirmado: { tone: 'neutral', icon: 'alarm_on', label: 'Recordatorio confirmado' },
  entregado: { tone: 'ok', icon: 'check_circle', label: 'Entregado' },
  vencido: { tone: 'danger', icon: 'event_busy', label: 'Vencido' },
  descartado: { tone: 'neutral', icon: 'close', label: 'Descartado' }
}

const URGENCY: Record<Urgency, Tone> = { danger: 'danger', warn: 'warn', neutral: 'neutral', past: 'neutral' }

const open = (path: string) => void window.app.miel.open(path)

/** Materias: la lista para elegir una, todo lo guardado de la elegida y el detalle de sus prácticas. */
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

  // La primera seguida, hasta que se elija otra.
  const current = selected ?? list?.find((m) => m.seguida)?.id ?? list?.[0]?.id ?? null

  useEffect(() => {
    if (current === null) return
    let active = true
    void window.app.materias.get(current).then((d) => active && setDetail(d))
    return () => {
      active = false
    }
  }, [current, version])

  if (list === null) return null
  if (list.length === 0) return <NoMaterias />

  const pick = (id: string) => {
    setSelected(id)
    setPractica(null)
  }
  const follow = async (id: string, seguida: boolean) => {
    setList(await window.app.materias.follow(id, seguida))
    setVersion((v) => v + 1)
  }

  const shown = detail?.id === current ? detail : null
  const practicaShown = shown?.practicas.find((p) => p.id === practica)
  if (shown && practicaShown) return <PracticaView materia={shown} practica={practicaShown} onBack={() => setPractica(null)} />

  const seguidas = list.filter((m) => m.seguida)
  const otras = list.filter((m) => !m.seguida)

  return (
    <div className="materias">
      <section className="materias-list" aria-labelledby="mis-materias">
        <h1 id="mis-materias" className="page-title">
          Materias
        </h1>
        {seguidas.length > 0 && (
          <nav aria-label="Materias seguidas" className="panel subj-list">
            {seguidas.map((m) => (
              <SubjectLink key={m.id} materia={m} current={m.id === current} onPick={pick} />
            ))}
          </nav>
        )}
        {otras.length > 0 && (
          <nav aria-label="Materias sin seguir" className="subj-list subj-list-off">
            {otras.map((m) => (
              <SubjectLink key={m.id} materia={m} current={m.id === current} onPick={pick} />
            ))}
          </nav>
        )}
        <p className="hint">El número es cuántas entregas tiene por delante.</p>
      </section>

      {shown && <MateriaPanel key={shown.id} materia={shown} onFollow={follow} onPractica={setPractica} />}
    </div>
  )
}

function NoMaterias() {
  return (
    <>
      <h1 className="page-title">Materias</h1>
      <section className="panel empty">
        <Hex size={44} background="var(--brand-soft)" color="var(--brand-ink)">
          <Icon name="menu_book" size={24} />
        </Hex>
        <div>
          <h2 className="section-title">Todavía no hay materias</h2>
          <p className="hint">Aparecen después de la primera sincronización con MIeL.</p>
        </div>
      </section>
    </>
  )
}

function SubjectLink({ materia, current, onPick }: { materia: MateriaResumen; current: boolean; onPick: (id: string) => void }) {
  return (
    <button type="button" className="subj" aria-current={current ? 'true' : undefined} onClick={() => onPick(materia.id)}>
      <span className="subj-name">{materia.nombre}</span>
      {!materia.seguida ? (
        <span className="tag tag-neutral">Sin seguir</span>
      ) : (
        materia.pendientes > 0 && (
          <span className="tag tag-honey" aria-label={`${materia.pendientes} entregas por delante`}>
            {materia.pendientes}
          </span>
        )
      )}
    </button>
  )
}

function MateriaPanel({
  materia,
  onFollow,
  onPractica
}: {
  materia: MateriaDetalle
  onFollow: (id: string, seguida: boolean) => Promise<void>
  onPractica: (id: string) => void
}) {
  const [tab, setTab] = useState<Tab>('practicas')
  const [busy, setBusy] = useState(false)
  const now = useNow()

  const toggle = async () => {
    setBusy(true)
    try {
      await onFollow(materia.id, !materia.seguida)
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="panel materia" aria-labelledby="materia">
      <header className="materia-head">
        <div className="materia-title">
          <h2 id="materia">{materia.nombre}</h2>
          <p className="hint">
            Comisión {materia.comision}. Código {materia.codigo}.
          </p>
        </div>
        <button type="button" role="switch" aria-checked={materia.seguida} className="switch" disabled={busy} onClick={() => void toggle()}>
          <span className="switch-track" aria-hidden="true" />
          Seguir esta materia
        </button>
      </header>

      {!materia.seguida && (
        <p className="notice notice-info materia-notice">
          <Icon name="info" />
          <span>Sin seguir, la app no la lee en MIeL. Lo que ya estaba guardado se sigue viendo acá.</span>
        </p>
      )}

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

      <div role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`} className="tabpanel">
        {tab === 'practicas' && <PracticasTab practicas={materia.practicas} now={now} onPick={onPractica} />}
        {tab === 'mensajes' && <MensajesTab mensajes={materia.mensajes} now={now} />}
        {tab === 'foros' && <ForosTab materia={materia} now={now} />}
        {tab === 'calendario' && <CalendarioTab materia={materia} now={now} />}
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
  if (practicas.length === 0) return <Empty>Todavía no hay prácticas publicadas.</Empty>
  return (
    <ul className="rows">
      {practicas.map((p) => (
        <li key={p.id}>
          <button type="button" className="row row-button" onClick={() => onPick(p.id)}>
            <span className="row-main">
              <span className="row-title">{p.nombre}</span>
              <span className="hint">{practicaLine(p, now)}</span>
            </span>
            <StatusTag {...practicaStatus(p, now)} />
            {counting(p, now) && (
              <span className={`tag tag-${URGENCY[urgency(p.vencimiento, now)]} countdown`}>
                <Icon name="timer" />
                {countdown(p.vencimiento, now)}
              </span>
            )}
          </button>
        </li>
      ))}
    </ul>
  )
}

function MensajesTab({ mensajes, now }: { mensajes: MensajeDeMateria[]; now: Date }) {
  const [selected, setSelected] = useState(mensajes[0]?.id ?? null)
  if (mensajes.length === 0) return <Empty>No hay mensajes de docentes.</Empty>
  const m = mensajes.find((x) => x.id === selected) ?? mensajes[0]!

  return (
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
          <button type="button" className="btn btn-primary" onClick={() => open(m.enlace)}>
            <Icon name="reply" />
            Responder en MIeL
          </button>
          <p className="hint">La app solo muestra los mensajes: para responder, se abre MIeL.</p>
        </div>
      </article>
    </div>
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
            <button type="button" className="btn btn-primary" onClick={() => open(p.enlace)}>
              <Icon name="open_in_new" />
              Ver en MIeL
            </button>
          </div>
        </div>
      </section>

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
                    <h3>{paso.numero ? `${paso.numero}º entrega` : 'Entrega'}</h3>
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
