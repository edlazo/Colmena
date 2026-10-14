import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto'

/**
 * Encriptado del archivo de la base de datos completo, con AES-256-GCM.
 * Formato: `NUDB` + versión (1 byte) + nonce (12) + datos encriptados + sello (16).
 * El sello detecta cualquier cambio en el archivo, incluida la cabecera.
 */

export const KEY_BYTES = 32

const HEADER = Buffer.from([0x4e, 0x55, 0x44, 0x42, 1]) // "NUDB", versión 1
const NONCE_BYTES = 12
const TAG_BYTES = 16

/** El archivo no se puede abrir: está dañado, fue modificado o la clave no es la suya. */
export class UnreadableDataError extends Error {
  constructor() {
    super('Los datos guardados no se pueden leer')
    this.name = 'UnreadableDataError'
  }
}

export function seal(key: Uint8Array, plaintext: Uint8Array): Buffer {
  // Un nonce nuevo por cada guardado: nunca se repite con la misma clave.
  const nonce = randomBytes(NONCE_BYTES)
  const cipher = createCipheriv('aes-256-gcm', key, nonce)
  cipher.setAAD(HEADER)
  const encrypted = Buffer.concat([cipher.update(plaintext), cipher.final()])
  return Buffer.concat([HEADER, nonce, encrypted, cipher.getAuthTag()])
}

export function unseal(key: Uint8Array, sealed: Uint8Array): Buffer {
  const data = Buffer.from(sealed.buffer, sealed.byteOffset, sealed.byteLength)
  const bodyStart = HEADER.length + NONCE_BYTES
  if (data.length < bodyStart + TAG_BYTES || !data.subarray(0, HEADER.length).equals(HEADER)) {
    throw new UnreadableDataError()
  }

  try {
    const decipher = createDecipheriv('aes-256-gcm', key, data.subarray(HEADER.length, bodyStart))
    decipher.setAAD(HEADER)
    decipher.setAuthTag(data.subarray(data.length - TAG_BYTES))
    return Buffer.concat([decipher.update(data.subarray(bodyStart, data.length - TAG_BYTES)), decipher.final()])
  } catch {
    throw new UnreadableDataError()
  }
}
