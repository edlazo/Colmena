import { useEffect, useState } from 'react'
import type { SyncState } from '../../shared/sync'

/** Estado de la sincronización; `null` mientras la interfaz todavía no lo recibió. */
export function useSyncState(): SyncState | null {
  const [state, setState] = useState<SyncState | null>(null)

  useEffect(() => {
    const unsubscribe = window.app.sync.onChange(setState)
    void window.app.sync.getState().then(setState)
    return unsubscribe
  }, [])

  return state
}
