import { describe, expect, it } from 'vitest'
import {
  chromeAcceptLanguages,
  chromeBrands,
  chromeRequestHeaders,
  chromeUserAgent
} from '../src/main/chrome-headers'
import { buildUpload } from '../src/core/miel/upload'

const ORIGIN = 'https://miel.unlam.edu.ar'
const ctx = { chromeVersion: '152.0.7977.149', origin: ORIGIN, currentPage: null }

it('arma el User-Agent de Chrome sin rastros de Electron ni de la app', () => {
  expect(chromeUserAgent('152.0.7977.149')).toBe(
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/152.0.0.0 Safari/537.36'
  )
})

// Valores que mandaron esas versiones reales de Chrome.
it.each([
  ['120.0.6099.71', '"Not_A Brand";v="8", "Chromium";v="120", "Google Chrome";v="120"'],
  ['122.0.6261.95', '"Chromium";v="122", "Not(A:Brand";v="24", "Google Chrome";v="122"'],
  ['124.0.6367.61', '"Chromium";v="124", "Google Chrome";v="124", "Not-A.Brand";v="99"']
])('reproduce el sec-ch-ua de Chrome %s', (version, expected) => {
  expect(chromeBrands(version)).toBe(expected)
})

it('arma los idiomas como Chrome', () => {
  expect(chromeAcceptLanguages('es-419')).toBe('es-419,es')
  expect(chromeAcceptLanguages('es')).toBe('es')
})

describe('navegación', () => {
  it('la primera página sale como una dirección escrita en la barra, sin Referer', () => {
    const headers = chromeRequestHeaders({ method: 'GET', path: '/' }, ctx)

    expect(headers).toMatchObject({
      'Sec-Fetch-Site': 'none',
      'Sec-Fetch-Mode': 'navigate',
      'Sec-Fetch-User': '?1',
      'Sec-Fetch-Dest': 'document',
      'Upgrade-Insecure-Requests': '1',
      'sec-ch-ua-mobile': '?0',
      'sec-ch-ua-platform': '"Windows"'
    })
    expect(headers['Accept']).toMatch(/^text\/html,/)
    expect(headers).not.toHaveProperty('Referer')
    expect(headers).not.toHaveProperty('X-Requested-With')
  })

  it('las cabeceras van en el orden de Chrome', () => {
    const headers = chromeRequestHeaders({ method: 'GET', path: '/' }, { ...ctx, currentPage: `${ORIGIN}/` })

    expect(Object.keys(headers)).toEqual([
      'sec-ch-ua',
      'sec-ch-ua-mobile',
      'sec-ch-ua-platform',
      'Upgrade-Insecure-Requests',
      'User-Agent',
      'Accept',
      'Sec-Fetch-Site',
      'Sec-Fetch-Mode',
      'Sec-Fetch-User',
      'Sec-Fetch-Dest',
      'Referer'
    ])
  })

  it('las siguientes salen como un enlace dentro del sitio', () => {
    const headers = chromeRequestHeaders(
      { method: 'GET', path: '/principal/interno/' },
      { ...ctx, currentPage: `${ORIGIN}/` }
    )

    expect(headers).toMatchObject({ 'Sec-Fetch-Site': 'same-origin', Referer: `${ORIGIN}/` })
  })
})

describe('formulario con archivo', () => {
  const upload = buildUpload({}, { field: 'archivo', name: 'tp.pdf', data: new Uint8Array([1]) }, () => 0)
  const practica = `${ORIGIN}/portafolio/entregas/comision/1001/id/90001`

  it('sale como el envío de un formulario desde la página de la práctica', () => {
    const headers = chromeRequestHeaders(
      { method: 'POST', path: '/portafolio/event/nuevaEntrega/comision/1001', upload },
      { ...ctx, currentPage: practica }
    )

    expect(Object.keys(headers)).toEqual([
      'Cache-Control',
      'sec-ch-ua',
      'sec-ch-ua-mobile',
      'sec-ch-ua-platform',
      'Origin',
      'Content-Type',
      'Upgrade-Insecure-Requests',
      'User-Agent',
      'Accept',
      'Sec-Fetch-Site',
      'Sec-Fetch-Mode',
      'Sec-Fetch-User',
      'Sec-Fetch-Dest',
      'Referer'
    ])
    expect(headers).toMatchObject({
      'Cache-Control': 'max-age=0',
      Origin: ORIGIN,
      'Content-Type': 'multipart/form-data; boundary=----WebKitFormBoundaryAAAAAAAAAAAAAAAA',
      'Sec-Fetch-Site': 'same-origin',
      'Sec-Fetch-Mode': 'navigate',
      Referer: practica
    })
  })
})

describe('pedidos del JavaScript del sitio', () => {
  it('el formulario de login sale igual que con jQuery', () => {
    const headers = chromeRequestHeaders(
      { method: 'POST', path: '/principal/event/login/', form: { usuario: 'u' }, ajax: 'json' },
      { ...ctx, currentPage: `${ORIGIN}/` }
    )

    expect(headers).toMatchObject({
      Accept: 'application/json, text/javascript, */*; q=0.01',
      'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8',
      'X-Requested-With': 'XMLHttpRequest',
      Origin: ORIGIN,
      Referer: `${ORIGIN}/`,
      'Sec-Fetch-Site': 'same-origin',
      'Sec-Fetch-Mode': 'cors',
      'Sec-Fetch-Dest': 'empty'
    })
    expect(headers).not.toHaveProperty('Upgrade-Insecure-Requests')
    expect(headers).not.toHaveProperty('Sec-Fetch-User')
  })

  it('una consulta GET no lleva Origin ni Content-Type', () => {
    const headers = chromeRequestHeaders(
      { method: 'GET', path: '/principal/event/isLogged/', ajax: 'any' },
      { ...ctx, currentPage: `${ORIGIN}/` }
    )

    expect(headers['Accept']).toBe('*/*')
    expect(headers).not.toHaveProperty('Origin')
    expect(headers).not.toHaveProperty('Content-Type')
  })
})
