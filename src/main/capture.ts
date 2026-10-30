import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { parseForumTopics, parseInbox, parsePracticas, parseSentList } from '../core/miel/pages'
import type { MielSession } from '../core/miel/session'

/**
 * Captura de páginas reales de MIeL para escribir y probar la lectura.
 * Es una herramienta de desarrollo (`npm run capturar`): no corre en la app instalada.
 * Además de las listas abre una práctica, un mensaje, la página para redactar uno, los enviados y el último
 * enviado, y un tema del foro. Elige uno que ya esté leído si lo
 * hay, así no se marca nada nuevo como leído; si no hay, abre el más reciente. Del material guarda la lista,
 * que trae todas las carpetas y archivos, sin bajar ninguno.
 */

export interface CaptureOptions {
  session: MielSession
  /** Carpeta donde se guardan las páginas. Tiene que estar fuera de git: son datos personales. */
  dir: string
  /** Comisión de la que se capturan las listas. Si falta, se usa la primera de la página principal. */
  comision?: string
  wait?: (ms: number) => Promise<void>
  random?: () => number
}

export interface CapturedPage {
  nombre: string
  path: string
  status: number
  /** Dirección final después de las redirecciones, o `null` si la página no cargó. */
  url: string | null
  bytes: number
}

/** Mensaje o tema que la captura abrió, y si ya estaba leído antes de abrirlo. */
export interface OpenedItem {
  id: string
  yaLeido: boolean
}

export interface CaptureReport {
  comisiones: string[]
  comision: string | null
  paginas: CapturedPage[]
  abiertos: { practica: string | null; mensaje: OpenedItem | null; tema: OpenedItem | null }
}

const MAIN_PAGE = '/principal/interno/'

/** Entre una página y la siguiente se espera de 3 a 15 segundos, igual que en una vuelta normal. */
const WAIT_MS = { min: 3_000, max: 15_000 }

/** Números de comisión que aparecen en los enlaces de una página, sin repetir y en orden. */
export function findComisionIds(html: string): string[] {
  const ids = new Set<string>()
  for (const match of html.matchAll(/\/comision\/(\d+)/g)) {
    if (match[1]) ids.add(match[1])
  }
  return [...ids]
}

export async function captureSamples(options: CaptureOptions): Promise<CaptureReport> {
  const { session, dir } = options
  const random = options.random ?? Math.random
  const wait = options.wait ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)))
  const report: CaptureReport = { comisiones: [], comision: null, paginas: [], abiertos: { practica: null, mensaje: null, tema: null } }

  await mkdir(dir, { recursive: true })

  const capture = async (nombre: string, path: string): Promise<string | null> => {
    await wait(WAIT_MS.min + random() * (WAIT_MS.max - WAIT_MS.min))
    const res = await session.request({ method: 'GET', path })
    const loaded = res.status >= 200 && res.status < 300
    report.paginas.push({
      nombre,
      path,
      status: res.status,
      url: loaded ? session.currentPage() : null,
      bytes: Buffer.byteLength(res.body)
    })
    await writeFile(join(dir, `${nombre}.html`), res.body)
    return loaded ? res.body : null
  }

  try {
    const main = await capture('interno', MAIN_PAGE)
    if (main === null) return report

    report.comisiones = findComisionIds(main)
    report.comision = options.comision ?? report.comisiones[0] ?? null
    const comision = report.comision
    if (comision !== null) {
      const practicas = await capture('practicas', `/portafolio/practicas/comision/${comision}`)
      const practica = practicas === null ? null : pickPractica(practicas)
      if (practica) {
        report.abiertos.practica = practica
        await capture('practica', `/portafolio/entregas/comision/${comision}/id/${practica}`)
      }

      const inbox = await capture('mensajes', `/mensajeria/entrada/comision/${comision}`)
      const mensaje = inbox === null ? null : pickMessage(inbox)
      if (mensaje) {
        report.abiertos.mensaje = mensaje
        await capture('mensaje', `/mensajeria/verEntrada/comision/${comision}/pag/1/from/entrada/id/${mensaje.id}`)
      }
      // Para escribir mensajes: el formulario de uno nuevo y lo enviado. Abrirlas no manda nada.
      await capture('redactar', `/mensajeria/redactar/comision/${comision}`)
      const sent = await capture('enviados', `/mensajeria/salida/comision/${comision}`)
      // El último enviado: la lista trae la fecha sin hora, y para reconocer un mensaje hace falta su texto.
      const enviado = sent === null ? null : pickSent(sent)
      if (enviado) await capture('enviado', `/mensajeria/verSalida/comision/${comision}/pag/1/from/salida/id/${enviado}`)

      const topics = await capture('foro', `/forov2/temas/comision/${comision}`)
      const tema = topics === null ? null : pickTopic(topics)
      if (tema) {
        report.abiertos.tema = tema
        await capture('tema', `/forov2/mensajes/comision/${comision}/tema/${tema.id}`)
      }

      await capture('archivos', `/contenido/archivos/comision/${comision}`)
    }
    await capture('calendario', '/calendario/calendario/')
    return report
  } finally {
    // El resumen se escribe aunque la captura se corte a la mitad.
    await writeFile(join(dir, 'captura.json'), JSON.stringify(report, null, 2))
  }
}

/** Una práctica corregida si hay, porque trae historial y observaciones; si no, una entregada o la primera. */
export function pickPractica(html: string): string | null {
  try {
    const practicas = parsePracticas(html).filter((p) => p.id !== '0')
    return (practicas.find((p) => p.correccion) ?? practicas.find((p) => p.entrega) ?? practicas[0])?.id ?? null
  } catch {
    return null
  }
}

/** El último enviado, o `null` si la bandeja está vacía o no se pudo leer. */
export function pickSent(html: string): string | null {
  try {
    return parseSentList(html)[0]?.id ?? null
  } catch {
    return null
  }
}

/** Un mensaje ya leído si hay; si no, el más reciente. `null` si la bandeja está vacía o no se pudo leer. */
export function pickMessage(html: string): OpenedItem | null {
  try {
    const { mensajes } = parseInbox(html)
    const pick = mensajes.find((m) => m.leido) ?? mensajes[0]
    return pick ? { id: pick.id, yaLeido: pick.leido } : null
  } catch {
    return null
  }
}

/** Un tema con mensajes y sin nada por leer si hay; si no, el primero con mensajes. */
export function pickTopic(html: string): OpenedItem | null {
  try {
    const temas = parseForumTopics(html).filter((t) => t.mensajes > 0)
    const pick = temas.find((t) => t.sinLeer === 0) ?? temas[0]
    return pick ? { id: pick.id, yaLeido: pick.sinLeer === 0 } : null
  } catch {
    return null
  }
}
