import { useEffect, useState } from 'react'
import type { AuthState } from '../../shared/auth'

/** Estado de la sesión de MIeL; `null` mientras la interfaz todavía no lo recibió. */
export function useAuthState(): AuthState | null {
  const [state, setState] = useState<AuthState | null>(null)

  useEffect(() => {
    const unsubscribe = window.app.auth.onChange(setState)
    void window.app.auth.getState().then(setState)
    return unsubscribe
  }, [])

  return state
}
