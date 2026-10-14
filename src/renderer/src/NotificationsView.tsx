import { useEffect, useState } from 'react'
import type { AppNotification } from '../../shared/notifications'
import { Hex, Icon } from './ui'
import { useNow } from './usePanel'
import { groupByDay, KIND_STYLE, type NotificationFilter } from './view/notifications'

/** Dentro de cada día alcanza con la hora. */
const CLOCK = new Intl.DateTimeFormat('es-AR', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' })

const FILTERS: { id: NotificationFilter; label: string }[] = [
  { id: 'todas', label: 'Todas' },
  { id: 'sin_leer', label: 'Sin leer' },
  { id: 'entregas', label: 'Entregas' },
  { id: 'docentes', label: 'Docentes' }
]

/** El historial de notificaciones: se cargan de nuevo cada vez que la lógica avisa un cambio. */
export function useNotifications(): { list: AppNotification[] | null; unread: number; setList: (list: AppNotification[]) => void } {
  const [list, setList] = useState<AppNotification[] | null>(null)
  useEffect(() => {
    let active = true
    const load = () => void window.app.notifications.list().then((l) => active && setList(l))
    const unsubscribe = window.app.notifications.onChange(load)
    load()
    return () => {
      active = false
      unsubscribe()
    }
  }, [])
  return { list, unread: list?.filter((n) => !n.leida).length ?? 0, setList }
}

/** Historial de notificaciones, agrupado por día. */
export function NotificationsView({ list, setList }: { list: AppNotification[] | null; setList: (list: AppNotification[]) => void }) {
  const [filter, setFilter] = useState<NotificationFilter>('todas')
  const now = useNow()
  if (list === null) return null

  const unread = list.filter((n) => !n.leida).length
  const groups = groupByDay(list, filter, now)

  return (
    <>
      <header className="page-head">
        <div>
          <h1 className="page-title">Notificaciones</h1>
          <p className="page-sub">{unread === 0 ? 'Leíste todo.' : unread === 1 ? 'Tenés 1 sin leer.' : `Tenés ${unread} sin leer.`}</p>
        </div>
        {unread > 0 && (
          <button type="button" className="btn btn-secondary" onClick={() => void window.app.notifications.markAllRead().then(setList)}>
            <Icon name="done_all" />
            Marcar todo como leído
          </button>
        )}
      </header>

      <div role="group" aria-label="Filtrar" className="actions">
        {FILTERS.map((f) => (
          <button key={f.id} type="button" className={f.id === filter ? 'chip chip-on' : 'chip'} aria-pressed={f.id === filter} onClick={() => setFilter(f.id)}>
            {f.label}
            {f.id === 'sin_leer' && unread > 0 && <span className="chip-count">{unread}</span>}
          </button>
        ))}
      </div>

      <section className="panel history" aria-label="Historial de notificaciones">
        {groups.length === 0 ? (
          <div className="empty">
            <Hex size={44} background="var(--brand-soft)" color="var(--brand-ink)">
              <Icon name="notifications_off" size={24} />
            </Hex>
            <div>
              <h2 className="section-title">No hay notificaciones</h2>
              <p className="hint">Cuando llegue una novedad o se acerque una entrega, la vas a ver acá. Se guardan los últimos 30 días.</p>
            </div>
          </div>
        ) : (
          groups.map((g) => (
            <div key={g.dia}>
              <h2 className="history-day">{g.dia}</h2>
              <ul>
                {g.items.map((n) => {
                  const style = KIND_STYLE[n.tipo]
                  const link = n.enlace
                  return (
                    <li key={n.id} className="row row-top">
                      <Hex background={style.background} color={style.color}>
                        <Icon name={style.icon} size={16} />
                      </Hex>
                      <div className="row-main">
                        {link ? (
                          <button type="button" className="row-title" style={{ fontWeight: n.leida ? 500 : 700 }} onClick={() => void window.app.miel.open(link)}>
                            {n.titulo}
                          </button>
                        ) : (
                          <span className="row-title" style={{ fontWeight: n.leida ? 500 : 700 }}>
                            {n.titulo}
                          </span>
                        )}
                        <span className="hint">{n.cuerpo}</span>
                      </div>
                      <div className="row-when">
                        <span className="hint">{CLOCK.format(new Date(n.creadaEl))}</span>
                        {!n.leida && <span className="tag tag-honey">Nuevo</span>}
                      </div>
                    </li>
                  )
                })}
              </ul>
            </div>
          ))
        )}
        <p className="hint history-foot">Se guardan los últimos 30 días.</p>
      </section>
    </>
  )
}
