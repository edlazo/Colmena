import { useEffect, useState } from 'react'
import type { UpdateState } from '../../shared/updates'

/** Estado de las actualizaciones de la app; `null` mientras la interfaz todavía no lo recibió. */
export function useUpdates(): UpdateState | null {
  const [state, setState] = useState<UpdateState | null>(null)

  useEffect(() => {
    const unsubscribe = window.app.updates.onChange(setState)
    void window.app.updates.getState().then(setState)
    return unsubscribe
  }, [])

  return state
}
