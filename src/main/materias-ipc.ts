import type { MateriasService } from '../core/materias/materias-service'
import { IpcChannel } from '../shared/api'
import type { Ipc } from './ipc'

export function registerMateriasIpc(materias: MateriasService, ipc: Ipc): void {
  const id = (value: unknown): string => {
    if (typeof value !== 'string' || !/^\d{1,12}$/.test(value)) throw new Error('Materia inválida')
    return value
  }

  ipc.handle(IpcChannel.materiasList, () => materias.list())
  ipc.handle(IpcChannel.materiasGet, (value) => materias.get(id(value)))
  ipc.handle(IpcChannel.materiasFollow, (value, seguida) => {
    if (typeof seguida !== 'boolean') throw new Error('Valor inválido')
    return materias.follow(id(value), seguida)
  })

  materias.onChange(() => ipc.send(IpcChannel.materiasChanged))
}
