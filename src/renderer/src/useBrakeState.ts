import { useEffect, useState } from 'react'
import type { BrakeState } from '../../shared/brake'

/** Estado del freno de emergencia; `null` mientras la interfaz todavía no lo recibió. */
export function useBrakeState(): BrakeState | null {
  const [state, setState] = useState<BrakeState | null>(null)

  useEffect(() => {
    const unsubscribe = window.app.brake.onChange(setState)
    void window.app.brake.getState().then(setState)
    return unsubscribe
  }, [])

  return state
}
