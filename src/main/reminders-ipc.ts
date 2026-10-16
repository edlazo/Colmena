import type { RemindersService } from '../core/reminders/reminders-service'
import { IpcChannel } from '../shared/api'
import type { DatosDeRecordatorio } from '../shared/reminders'
import { isMielId, type Ipc } from './ipc'

const MAX_TEXT = 500
const STAMP = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/

/** La pantalla de recordatorios. Confirmar, descartar y las prórrogas van por la IPC del panel. */
export function registerRemindersIpc(reminders: RemindersService, ipc: Ipc): void {
  const id = (value: unknown): number => {
    if (typeof value !== 'number' || !Number.isInteger(value) || value <= 0) throw new Error('Recordatorio inválido')
    return value
  }

  ipc.handle(IpcChannel.reminderList, () => reminders.list())
  ipc.handle(IpcChannel.reminderMarkDelivered, (value) => reminders.markDelivered(id(value)))
  ipc.handle(IpcChannel.reminderRestore, (value) => reminders.restore(id(value)))
  ipc.handle(IpcChannel.reminderEdit, (value, datos) => reminders.edit(id(value), reminderData(datos)))
  ipc.handle(IpcChannel.reminderCreate, (datos) => reminders.create(reminderData(datos)))
}

/** El formato no alcanza: el 31/02 o las 25:99 no existen. Se arma la fecha y se ve que no se corra. */
function isRealDate(stamp: string): boolean {
  const [y, mo, d, h, mi] = stamp.split(/[-T:]/).map(Number) as [number, number, number, number, number]
  const date = new Date(y, mo - 1, d, h, mi)
  return date.getMonth() === mo - 1 && date.getDate() === d && date.getHours() === h && date.getMinutes() === mi
}

/** Lo que llega del editor, revisado campo por campo: no se guarda nada que no sea lo esperado. */
export function reminderData(value: unknown): DatosDeRecordatorio {
  const v = (typeof value === 'object' && value !== null ? value : {}) as Record<string, unknown>
  const text = (field: string, required: boolean): string | null => {
    const raw = v[field]
    if (raw === null || raw === undefined || raw === '') {
      if (required) throw new Error(`Falta ${field}`)
      return null
    }
    if (typeof raw !== 'string' || raw.trim() === '' || raw.length > MAX_TEXT) throw new Error(`Valor inválido en ${field}`)
    return raw.trim()
  }

  const vence = text('vence', true)!
  if (!STAMP.test(vence) || !isRealDate(vence)) throw new Error('Fecha inválida')
  const comisionId = text('comisionId', false)
  if (comisionId !== null && !isMielId(comisionId)) throw new Error('Materia inválida')

  return { titulo: text('titulo', true)!, vence, comisionId, formato: text('formato', false), notas: text('notas', false) }
}
