import type { UpdateState } from '../../../shared/updates'
import { when } from './syncView'

/** La línea de Cuenta que dice en qué anda la búsqueda de versiones nuevas. */
export function updateLine(state: UpdateState, now: Date = new Date()): string {
  switch (state.status) {
    case 'disabled':
      return 'Las actualizaciones funcionan en la app instalada.'
    case 'idle':
      return state.checkedAt ? `Tenés la última versión. Se buscó por última vez: ${when(state.checkedAt, now)}.` : 'Tenés la última versión.'
    case 'checking':
      return 'Buscando una versión nueva…'
    case 'downloading':
      return `Bajando la versión ${state.latest}: ${state.percent} %.`
    case 'ready':
      return `La versión ${state.latest} está lista. Se instala al tocar "Actualizar" o la próxima vez que salgas de Colmena.`
    case 'error':
      // El detalle técnico va al registro: trae direcciones y estados HTTP que no le dicen nada a nadie.
      return 'No se pudo buscar una versión nueva. Se vuelve a intentar más tarde.'
  }
}

/** "Buscar actualizaciones" sirve cuando no hay una búsqueda o una descarga en curso, ni una versión lista. */
export const canCheck = (state: UpdateState) => state.status === 'idle' || state.status === 'error'
