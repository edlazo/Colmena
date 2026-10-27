/** El texto de un PDF, para la búsqueda: con el nombre del archivo, en la carpeta de los textos. */
export function textName(name: string): string {
  return `${name}.txt`
}

/**
 * Nombre en la PC: el número de MIeL, único en la comisión, y el nombre del archivo sin lo que
 * Windows no acepta. Se recorta por el principio para no perder la extensión.
 */
export function fileName(id: string, archivo: string | null): string {
  const clean = (archivo ?? '')
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, '_')
    .replace(/[. ]+$/, '')
    .slice(-120)
  return `${id}-${clean || 'archivo'}`
}
