import type { EntregasService } from '../core/entregas/entregas-service'
import { IpcChannel } from '../shared/api'
import { isMielId, type Ipc } from './ipc'

export function registerEntregasIpc(entregas: EntregasService, ipc: Ipc): void {
  const id = (value: unknown): string => {
    if (!isMielId(value)) throw new Error('Número inválido')
    return value
  }

  ipc.handle(IpcChannel.entregasForm, (comisionId, practicaId) => entregas.form(id(comisionId), id(practicaId)))
}
