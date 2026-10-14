import { randomBytes } from 'node:crypto'
import { describe, expect, it } from 'vitest'
import { KEY_BYTES, seal, UnreadableDataError, unseal } from '../src/core/db/cipher'

const key = randomBytes(KEY_BYTES)
const text = Buffer.from('prácticas, mensajes y recordatorios')

describe('seal / unseal', () => {
  it('devuelve lo mismo que se guardó', () => {
    expect(unseal(key, seal(key, text)).equals(text)).toBe(true)
  })

  it('no deja el contenido a la vista', () => {
    expect(seal(key, text).includes(text)).toBe(false)
  })

  it('cada guardado sale distinto aunque el contenido sea el mismo', () => {
    expect(seal(key, text).equals(seal(key, text))).toBe(false)
  })

  it('no abre con otra clave', () => {
    expect(() => unseal(randomBytes(KEY_BYTES), seal(key, text))).toThrow(UnreadableDataError)
  })

  it.each([
    ['la cabecera', 0],
    ['el nonce', 6],
    ['los datos', 20],
    ['el sello', -1]
  ])('detecta un cambio en %s', (_parte, position) => {
    const sealed = seal(key, text)
    const index = position < 0 ? sealed.length + position : position
    sealed[index] = sealed[index]! ^ 0xff

    expect(() => unseal(key, sealed)).toThrow(UnreadableDataError)
  })

  it('rechaza un archivo cortado o que no es de la app', () => {
    expect(() => unseal(key, seal(key, text).subarray(0, 10))).toThrow(UnreadableDataError)
    expect(() => unseal(key, Buffer.from('SQLite format 3\0'.repeat(4)))).toThrow(UnreadableDataError)
  })
})
