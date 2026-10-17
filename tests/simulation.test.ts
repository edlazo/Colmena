import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { SimulationSetting } from '../src/main/simulation'

const newFile = () => join(mkdtempSync(join(tmpdir(), 'simulacion-')), 'simulacion.txt')

it('sin archivo, o con cualquier otra cosa, el modo simulación está prendido', () => {
  const file = newFile()
  expect(new SimulationSetting(file).get()).toBe(true)
  writeFileSync(file, 'no se')
  expect(new SimulationSetting(file).get()).toBe(true)
})

it('apagarlo queda guardado para la próxima vez que se abra la app', () => {
  const file = newFile()
  new SimulationSetting(file).set(false)
  expect(readFileSync(file, 'utf8')).toBe('apagado')
  expect(new SimulationSetting(file).get()).toBe(false)
})
