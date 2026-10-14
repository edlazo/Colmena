import { expect, it } from 'vitest'
import { isMielPath } from '../src/core/miel/links'

it('solo acepta rutas dentro de MIeL', () => {
  expect(isMielPath('/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002')).toBe(true)
  expect(isMielPath('/portafolio/entregas/comision/1001/id/613')).toBe(true)

  expect(isMielPath('https://otro.sitio/')).toBe(false)
  expect(isMielPath('//otro.sitio/x')).toBe(false)
  expect(isMielPath('/a/../../etc')).toBe(false)
  expect(isMielPath('/buscar?q=1')).toBe(false)
  expect(isMielPath('mensajeria')).toBe(false)
  expect(isMielPath(42)).toBe(false)
})
