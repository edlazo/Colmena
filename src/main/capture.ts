import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { MielSession } from '../core/miel/session'

/**
 * Captura de páginas reales de MIeL para escribir y probar la lectura.
 * Es una herramienta de desarrollo (`npm run capturar`): no corre en la app instalada.
 * Solo pide listas; no abre ningún mensaje ni tema, así que nada queda marcado como leído.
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

export interface CaptureReport {
  comisiones: string[]
  comision: string | null
  paginas: CapturedPage[]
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
  const report: CaptureReport = { comisiones: [], comision: null, paginas: [] }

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
    if (report.comision !== null) {
      await capture('practicas', `/portafolio/practicas/comision/${report.comision}`)
      await capture('mensajes', `/mensajeria/entrada/comision/${report.comision}`)
      await capture('foro', `/forov2/temas/comision/${report.comision}`)
    }
    await capture('calendario', '/calendario/calendario/')
    return report
  } finally {
    // El resumen se escribe aunque la captura se corte a la mitad.
    await writeFile(join(dir, 'captura.json'), JSON.stringify(report, null, 2))
  }
}
