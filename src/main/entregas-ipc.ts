import type { EntregasService } from '../core/entregas/entregas-service'
import { IpcChannel } from '../shared/api'
import { MAX_MENSAJE, type EnvioDeEntrega, type PedidoDeEntrega } from '../shared/entregas'
import { isMielId, type Ipc } from './ipc'
import type { SimulationSetting } from './simulation'

const MAX_RUTA = 1024

export function registerEntregasIpc(entregas: EntregasService, simulation: SimulationSetting, ipc: Ipc): void {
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
  const envio = (value: unknown): EnvioDeEntrega => {
    if (typeof value !== 'object' || value === null) throw new Error('Envío inválido')
    const e = value as Record<string, unknown>
    if (typeof e['token'] !== 'string' || !/^[0-9a-f-]{36}$/.test(e['token'])) throw new Error('Envío inválido')
    if (typeof e['simulada'] !== 'boolean') throw new Error('Envío inválido')
    return { token: e['token'], simulada: e['simulada'] }
  }

  ipc.handle(IpcChannel.entregasForm, (comisionId, practicaId) => entregas.form(id(comisionId), id(practicaId)))
  ipc.handle(IpcChannel.entregasSend, (value, archivo, confirmacion) => entregas.send(pedido(value), ruta(archivo), envio(confirmacion)))
  ipc.handle(IpcChannel.entregasCountdown, (value) => {
    if (typeof value !== 'boolean') throw new Error('Valor inválido')
    entregas.countdown(value)
  })
  ipc.handle(IpcChannel.entregasGetSimulation, () => simulation.get())
  ipc.handle(IpcChannel.entregasSetSimulation, (value) => {
    if (typeof value !== 'boolean') throw new Error('Valor inválido')
    return simulation.set(value)
  })
}
