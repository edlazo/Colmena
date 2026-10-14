import { useCallback, useEffect, useState } from 'react'
import type { PanelData } from '../../shared/panel'

/**
 * Datos del panel. Se vuelven a pedir cada vez que la lógica avisa que cambiaron.
 * `apply` guarda el panel que devuelve una acción, sin pedirlo de nuevo.
 */
export function usePanel(): { data: PanelData | null; apply: (data: PanelData) => void } {
  const [data, setData] = useState<PanelData | null>(null)

  useEffect(() => {
    let active = true
    const load = () => void window.app.panel.get().then((d) => active && setData(d))
    const unsubscribe = window.app.panel.onChange(load)
    load()
    return () => {
      active = false
      unsubscribe()
    }
  }, [])

  return { data, apply: useCallback((d: PanelData) => setData(d), []) }
}

/** La hora actual, que se actualiza cada medio minuto para las cuentas regresivas. */
export function useNow(intervalMs = 30_000): Date {
  const [now, setNow] = useState(() => new Date())
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), intervalMs)
    return () => clearInterval(timer)
  }, [intervalMs])
  return now
}
