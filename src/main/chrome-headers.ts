import type { MielRequest } from '../core/miel/session'

/**
 * Cabeceras que manda Chrome en Windows, para la versión del motor que trae Electron.
 * Sin esto las peticiones salen con el nombre de la app y de Electron, y sin las
 * cabeceras `sec-ch-ua` y `Sec-Fetch-*` de un navegador.
 */

const NAVIGATION_ACCEPT =
  'text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7'

/** Chrome informa solo la versión mayor. */
export function chromeUserAgent(chromeVersion: string): string {
  return `Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${majorOf(chromeVersion)}.0.0.0 Safari/537.36`
}

/** Idiomas como los configura Chrome por defecto: el del sistema y su idioma base. */
export function chromeAcceptLanguages(locale: string): string {
  const base = locale.split('-')[0] ?? locale
  return base === locale ? locale : `${locale},${base}`
}

const GREASE_CHARS = [' ', '(', ':', '-', '.', '/', ')', ';', '=', '?', '_']
const GREASE_VERSIONS = ['8', '99', '24']
const BRAND_ORDERS = [
  [0, 1, 2],
  [0, 2, 1],
  [1, 0, 2],
  [1, 2, 0],
  [2, 0, 1],
  [2, 1, 0]
]

/**
 * Valor de `sec-ch-ua`. Chrome agrega una marca inventada y cambia el orden
 * según la versión mayor; esto reproduce esa misma cuenta.
 */
export function chromeBrands(chromeVersion: string): string {
  const major = majorOf(chromeVersion)
  const seed = Number(major)
  const grease = `Not${GREASE_CHARS[seed % 11]}A${GREASE_CHARS[(seed + 1) % 11]}Brand`
  const brands = [
    `"${grease}";v="${GREASE_VERSIONS[seed % 3]}"`,
    `"Chromium";v="${major}"`,
    `"Google Chrome";v="${major}"`
  ]
  const ordered: string[] = []
  BRAND_ORDERS[seed % 6]?.forEach((position, i) => {
    ordered[position] = brands[i] ?? ''
  })
  return ordered.join(', ')
}

export interface ChromeRequestContext {
  chromeVersion: string
  /** Origen de MIeL, por ejemplo `https://miel.unlam.edu.ar`. */
  origin: string
  /** Página abierta en este momento, o `null` si todavía no se abrió ninguna. */
  currentPage: string | null
}

/**
 * Cabeceras de una petición: una navegación a una página o un pedido del JavaScript del sitio.
 * Las claves van en el mismo orden en que las manda Chrome.
 */
export function chromeRequestHeaders(req: MielRequest, ctx: ChromeRequestContext): Record<string, string> {
  const userAgent = chromeUserAgent(ctx.chromeVersion)
  const brands = chromeBrands(ctx.chromeVersion)
  const headers: Record<string, string> = {}

  if (req.ajax) {
    headers['sec-ch-ua-platform'] = '"Windows"'
    headers['X-Requested-With'] = 'XMLHttpRequest'
    headers['User-Agent'] = userAgent
    headers['Accept'] = req.ajax === 'json' ? 'application/json, text/javascript, */*; q=0.01' : '*/*'
    headers['sec-ch-ua'] = brands
    if (req.form) headers['Content-Type'] = 'application/x-www-form-urlencoded; charset=UTF-8'
    headers['sec-ch-ua-mobile'] = '?0'
    if (req.form) headers['Origin'] = ctx.origin
    headers['Sec-Fetch-Site'] = 'same-origin'
    headers['Sec-Fetch-Mode'] = 'cors'
    headers['Sec-Fetch-Dest'] = 'empty'
    headers['Referer'] = ctx.currentPage ?? `${ctx.origin}/`
    return headers
  }

  // El envío de un formulario con archivo es una navegación que sale de la página abierta.
  if (req.upload) headers['Cache-Control'] = 'max-age=0'
  headers['sec-ch-ua'] = brands
  headers['sec-ch-ua-mobile'] = '?0'
  headers['sec-ch-ua-platform'] = '"Windows"'
  if (req.upload) {
    headers['Origin'] = ctx.origin
    headers['Content-Type'] = `multipart/form-data; boundary=${req.upload.boundary}`
  }
  headers['Upgrade-Insecure-Requests'] = '1'
  headers['User-Agent'] = userAgent
  headers['Accept'] = NAVIGATION_ACCEPT
  // Sin página abierta es una dirección escrita en la barra; con una abierta, un enlace dentro del sitio.
  headers['Sec-Fetch-Site'] = ctx.currentPage ? 'same-origin' : 'none'
  headers['Sec-Fetch-Mode'] = 'navigate'
  headers['Sec-Fetch-User'] = '?1'
  headers['Sec-Fetch-Dest'] = 'document'
  if (ctx.currentPage) headers['Referer'] = ctx.currentPage
  return headers
}

function majorOf(chromeVersion: string): string {
  return chromeVersion.split('.')[0] ?? chromeVersion
}
