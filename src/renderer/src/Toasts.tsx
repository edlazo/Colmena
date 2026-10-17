import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from 'react'
import type { NotificationKind } from '../../shared/notifications'
import { Icon } from './ui'

/** Se van solos a los 6 segundos; con el mouse encima o con el foco, se quedan. */
const TOAST_MS = 6_000
/** Se ven hasta tres a la vez; el resto queda en Notificaciones. */
const MAX_TOASTS = 3

type Tone = 'ok' | 'info' | 'warn' | 'error'

export interface ToastInput {
  tone: Tone
  text: string
  action?: { label: string; run: () => void }
}

interface ToastItem extends ToastInput {
  id: number
}

const TONE_ICON: Record<Tone, { icon: string; color: string }> = {
  ok: { icon: 'check_circle', color: '#6EFFDD' },
  info: { icon: 'sync', color: '#8EC5FF' },
  warn: { icon: 'timer', color: '#F2B01E' },
  error: { icon: 'error', color: '#FF8A80' }
}

/** Tono de un aviso en la app que llega de la lógica, según el tipo de novedad. */
export function toneFor(tipo: NotificationKind): Tone {
  if (tipo === 'freno') return 'error'
  if (tipo === 'registrada') return 'ok'
  if (tipo === 'entrega' || tipo === 'recordatorio' || tipo === 'prorroga') return 'warn'
  return 'info'
}

const ToastContext = createContext<(toast: ToastInput) => void>(() => {})

/** Para mostrar un aviso en la app después de una acción, por ejemplo "Recordatorio confirmado". */
export function useToast(): (toast: ToastInput) => void {
  return useContext(ToastContext)
}

/** Avisos en la app, abajo a la derecha: los de las acciones y los que manda la lógica. */
export function ToastHost({ children, onOpenNotifications }: { children: ReactNode; onOpenNotifications: () => void }) {
  const [toasts, setToasts] = useState<ToastItem[]>([])
  const next = useRef(1)

  const remove = useCallback((id: number) => setToasts((list) => list.filter((t) => t.id !== id)), [])
  const push = useCallback((toast: ToastInput) => {
    const id = next.current++
    setToasts((list) => [...list, { ...toast, id }].slice(-MAX_TOASTS))
  }, [])

  useEffect(
    () =>
      window.app.notifications.onToast((t) => {
        const link = t.enlace
        push({
          tone: toneFor(t.tipo),
          text: t.cuerpo ? `${t.titulo}. ${t.cuerpo}` : t.titulo,
          action: link ? { label: 'Ver en MIeL', run: () => void window.app.miel.open(link) } : { label: 'Ver', run: onOpenNotifications }
        })
      }),
    [push, onOpenNotifications]
  )

  return (
    <ToastContext.Provider value={push}>
      {children}
      <div className="toasts">
        {toasts.map((t) => (
          <ToastView key={t.id} toast={t} onClose={() => remove(t.id)} />
        ))}
      </div>
    </ToastContext.Provider>
  )
}

function ToastView({ toast, onClose }: { toast: ToastItem; onClose: () => void }) {
  const [held, setHeld] = useState(false)
  // Un error no se va solo: hay que leerlo.
  const sticky = toast.tone === 'error'

  useEffect(() => {
    if (held || sticky) return
    const timer = setTimeout(onClose, TOAST_MS)
    return () => clearTimeout(timer)
  }, [held, sticky, onClose])

  const { icon, color } = TONE_ICON[toast.tone]
  return (
    <div
      className="toast"
      role={toast.tone === 'error' ? 'alert' : 'status'}
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <Icon name={icon} style={{ color }} />
      <p>{toast.text}</p>
      {toast.action && (
        <button
          type="button"
          className="toast-action"
          onClick={() => {
            toast.action?.run()
            onClose()
          }}
        >
          {toast.action.label}
        </button>
      )}
      <button type="button" className="toast-close" aria-label="Cerrar" onClick={onClose}>
        <Icon name="close" size={18} />
      </button>
    </div>
  )
}
