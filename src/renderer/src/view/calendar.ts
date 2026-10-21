import type { CalendarState } from '../../../shared/calendar'
import { momentAt } from './time'

type Connected = Extract<CalendarState, { status: 'connected' }>

/** Debajo de la cuenta conectada: "4 entregas en el calendario “Colmena”. Actualizado hoy a las 15:02." */
export function connectedLine(state: Connected, now: Date): string {
  if (!state.syncedAt) return 'Cargando las entregas en el calendario “Colmena”…'
  const entregas = state.eventos === 1 ? '1 entrega' : `${state.eventos} entregas`
  return `${entregas} en el calendario “Colmena”. Actualizado ${momentAt(state.syncedAt, now)}.`
}

/** Con el permiso vencido: desde cuándo no se actualiza, si se sabe. */
export function expiredLine(syncedAt: string | null, now: Date): string | null {
  return syncedAt ? `No se pudo actualizar desde ${momentAt(syncedAt, now)}.` : null
}

/** La letra de la cuenta de Google, en el círculo. */
export const accountInitial = (email: string | null) => (email?.trim()[0] ?? 'G').toUpperCase()
