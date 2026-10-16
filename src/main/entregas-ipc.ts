import type { EntregasService } from '../core/entregas/entregas-service'
import { IpcChannel } from '../shared/api'
import { MAX_MENSAJE, type PedidoDeEntrega } from '../shared/entregas'
import { isMielId, type Ipc } from './ipc'

const MAX_RUTA = 1024

export function registerEntregasIpc(entregas: EntregasService, ipc: Ipc): void {
  const id = (value: unknown): string => {
    if (!isMielId(value)) throw new Error('Número inválido')
    return value
  }

  // Solo la forma: si el docente y el grupo están en el formulario, y el archivo, lo revisa el servicio.
  const pedido = (value: unknown): PedidoDeEntrega => {
    if (typeof value !== 'object' || value === null) throw new Error('Pedido inválido')
    const p = value as Record<string, unknown>
    if (p['grupo'] !== null && !isMielId(p['grupo'])) throw new Error('Grupo inválido')
    if (typeof p['mensaje'] !== 'string' || p['mensaje'].length > MAX_MENSAJE) throw new Error('Mensaje inválido')
    return {
      comisionId: id(p['comisionId']),
      practicaId: id(p['practicaId']),
      docente: id(p['docente']),
      grupo: p['grupo'],
      mensaje: p['mensaje']
    }
  }
  const ruta = (value: unknown): string => {
    if (typeof value !== 'string' || value === '' || value.length > MAX_RUTA) throw new Error('Archivo inválido')
    return value
  }

  ipc.handle(IpcChannel.entregasForm, (comisionId, practicaId) => entregas.form(id(comisionId), id(practicaId)))
  ipc.handle(IpcChannel.entregasSimulate, (value, archivo) => entregas.simulate(pedido(value), ruta(archivo)))
}
