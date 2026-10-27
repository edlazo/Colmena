import { net, protocol } from 'electron'
import { pathToFileURL } from 'node:url'
import type { MaterialService } from '../core/material/material-service'
import type { MaterialSync } from '../core/material/material-sync'
import { MATERIAL_SCHEME, type MaterialOpener } from '../core/material/opener'
import { IpcChannel } from '../shared/api'
import { FORMATOS_DE_MATERIAL, type BusquedaDeMaterial } from '../shared/material'
import { isMielId, type Ipc } from './ipc'

export function registerMaterialIpc(material: MaterialService, sync: MaterialSync, opener: MaterialOpener, ipc: Ipc): void {
  const id = (value: unknown): string => {
    if (!isMielId(value)) throw new Error('Material inválido')
    return value
  }

  ipc.handle(IpcChannel.materialGet, (comisionId) => material.get(id(comisionId)))
  ipc.handle(IpcChannel.materialSearch, (busqueda) => material.search(readBusqueda(busqueda)))
  ipc.handle(IpcChannel.materialProgress, () => material.progress())
  ipc.handle(IpcChannel.materialOpen, (comisionId, elementoId) => opener.open(id(comisionId), id(elementoId)))
  ipc.handle(IpcChannel.materialOpenOutside, (comisionId, elementoId) => opener.openOutside(id(comisionId), id(elementoId)))
  ipc.handle(IpcChannel.materialShowInFolder, (comisionId, elementoId) => opener.showInFolder(id(comisionId), id(elementoId)))
  ipc.handle(IpcChannel.materialShowFolder, (comisionId) => opener.showFolder(id(comisionId)))
  ipc.handle(IpcChannel.materialDownloadNow, (comisionId, elementoId) => sync.downloadNow(id(comisionId), id(elementoId)))

  material.onChange(() => ipc.send(IpcChannel.materialChanged))
}

/** El protocolo del visor tiene que declararse antes de que la app esté lista. */
export function declareMaterialScheme(): void {
  protocol.registerSchemesAsPrivileged([{ scheme: MATERIAL_SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } }])
}

/** Sirve al visor los PDF y las imágenes ya bajados, pedidos por comisión y número. Nada más. */
export function registerMaterialProtocol(opener: MaterialOpener): void {
  protocol.handle(MATERIAL_SCHEME, (req) => {
    const url = new URL(req.url)
    const [, comisionId, elementoId, ...rest] = url.pathname.split('/')
    const path =
      url.host === 'archivo' && rest.length === 0 && isMielId(comisionId) && isMielId(elementoId) ? opener.viewerPath(comisionId, elementoId) : null
    return path ? net.fetch(pathToFileURL(path).href) : new Response(null, { status: 404 })
  })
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
