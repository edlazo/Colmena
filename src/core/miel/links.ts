/** Ruta de MIeL que la interfaz puede pedir abrir: solo letras, números y separadores, sin ".." ni "//". */
const MIEL_PATH = /^\/[A-Za-z0-9_\-/.]*$/

/** ¿Es una ruta dentro de MIeL que se puede abrir en el navegador? Nunca otra dirección. */
export function isMielPath(value: unknown): value is string {
  return typeof value === 'string' && value.length <= 300 && MIEL_PATH.test(value) && !value.includes('..') && !value.includes('//')
}
