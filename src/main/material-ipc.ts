import type { MaterialService } from '../core/material/material-service'
import type { MaterialSync } from '../core/material/material-sync'
import { IpcChannel } from '../shared/api'
import { FORMATOS_DE_MATERIAL, type BusquedaDeMaterial } from '../shared/material'
import { isMielId, type Ipc } from './ipc'

/** Abrir llega con el visor; mientras tanto la ventana muestra este motivo. */
const NOT_YET = 'Todavía no se puede abrir el material desde Colmena.'

export function registerMaterialIpc(material: MaterialService, sync: MaterialSync, ipc: Ipc): void {
  const id = (value: unknown): string => {
    if (!isMielId(value)) throw new Error('Material inválido')
    return value
  }
  const notYet = (comisionId: unknown, elementoId?: unknown): never => {
    id(comisionId)
    if (elementoId !== undefined) id(elementoId)
    throw new Error(NOT_YET)
  }

  ipc.handle(IpcChannel.materialGet, (comisionId) => material.get(id(comisionId)))
  ipc.handle(IpcChannel.materialSearch, (busqueda) => material.search(readBusqueda(busqueda)))
  ipc.handle(IpcChannel.materialProgress, () => material.progress())
  ipc.handle(IpcChannel.materialOpen, (comisionId, elementoId) => {
    id(comisionId)
    id(elementoId)
    return { en: 'error', motivo: NOT_YET }
  })
  ipc.handle(IpcChannel.materialOpenOutside, notYet)
  ipc.handle(IpcChannel.materialShowInFolder, notYet)
  ipc.handle(IpcChannel.materialShowFolder, (comisionId) => notYet(comisionId))
  ipc.handle(IpcChannel.materialDownloadNow, (comisionId, elementoId) => sync.downloadNow(id(comisionId), id(elementoId)))

  material.onChange(() => ipc.send(IpcChannel.materialChanged))
}


/** Valida los filtros que llegan de la ventana. Lanza un error si algo no tiene la forma esperada. */
export function readBusqueda(value: unknown): BusquedaDeMaterial {
  if (typeof value !== 'object' || value === null) throw new Error('Búsqueda inválida')
  const { texto, formatos, obligatoria, desde, hasta, sinVer } = value as Record<string, unknown>
  if (typeof texto !== 'string' || texto.length > 200) throw new Error('Búsqueda inválida')
  const busqueda: BusquedaDeMaterial = { texto }
  if (formatos !== undefined) {
    if (!Array.isArray(formatos) || formatos.length > FORMATOS_DE_MATERIAL.length) throw new Error('Formatos inválidos')
    if (!formatos.every((f) => FORMATOS_DE_MATERIAL.includes(f))) throw new Error('Formatos inválidos')
    busqueda.formatos = formatos
  }
  if (obligatoria !== undefined) {
    if (typeof obligatoria !== 'boolean') throw new Error('Filtro inválido')
    busqueda.obligatoria = obligatoria
  }
  if (sinVer !== undefined) {
    if (typeof sinVer !== 'boolean') throw new Error('Filtro inválido')
    busqueda.sinVer = sinVer
  }
  if (desde !== undefined) busqueda.desde = realDate(desde)
  if (hasta !== undefined) busqueda.hasta = realDate(hasta)
  return busqueda
}

/** `aaaa-mm-dd` de un día que existe: el 31/02 no pasa. */
function realDate(value: unknown): string {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)) throw new Error('Fecha inválida')
  const date = new Date(`${value}T00:00:00Z`)
  if (Number.isNaN(date.getTime()) || !date.toISOString().startsWith(value)) throw new Error('Fecha inválida')
  return value
}
