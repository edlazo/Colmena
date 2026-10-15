import { describe, expect, it } from 'vitest'
import { dropProblem, fileSize } from '../src/renderer/src/view/delivery'

describe('entregar', () => {
  it('solo se toma un archivo suelto: ni varios ni una carpeta', () => {
    expect(dropProblem(1, false)).toBeNull()
    expect(dropProblem(2, false)).toMatch(/varios archivos/)
    expect(dropProblem(1, true)).toMatch(/una carpeta/)
  })

  it('el peso del archivo, en la unidad que se lee mejor', () => {
    expect(fileSize(0)).toBe('0 bytes')
    expect(fileSize(1)).toBe('1 byte')
    expect(fileSize(850 * 1024)).toBe('850 KB')
    expect(fileSize(2.4 * 1024 * 1024)).toBe('2,4 MB')
    expect(fileSize(52.3 * 1024 * 1024)).toBe('52,3 MB')
  })
})
