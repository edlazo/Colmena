import type { PasoDePractica, PracticaDeMateria } from '../../../shared/materias'
import { grupo, modalidad } from './materias'
import { parseLocal } from './time'

/**
 * Lo más que acepta MIeL por entrega.
 * shortcut: MIeL dice "hasta 40 MB" y no sabemos si cuenta 40 × 1024 × 1024 o 40.000.000 bytes; confirmarlo con la primera entrega real.
 */
export const MAX_BYTES = 40 * 1024 * 1024

/** Por qué no se toma lo que se soltó en la zona, o `null` si es un solo archivo. */
export function dropProblem(count: number, isFolder: boolean): string | null {
  if (count > 1) return 'Soltaste varios archivos. MIeL acepta uno solo por entrega: juntalos en un .zip o elegí uno.'
  if (isFolder) return 'Soltaste una carpeta. Comprimila en un .zip y soltá ese archivo.'
  return null
}

/** Por qué no se puede entregar el archivo, o `null` si está listo. */
export function fileProblem(bytes: number): string | null {
  if (bytes === 0) return 'El archivo está vacío. Abrilo para revisar que se haya guardado bien y elegilo de nuevo.'
  if (bytes > MAX_BYTES) return `Pesa ${fileSize(bytes - MAX_BYTES)} más de lo que acepta MIeL. Comprimilo o dividilo, y elegí otro archivo.`
  return null
}

/** El peso de un archivo como se lee en pantalla: "0 bytes", "850 KB", "2,4 MB". */
export function fileSize(bytes: number): string {
  if (bytes < 1024) return bytes === 1 ? '1 byte' : `${bytes} bytes`
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
  return `${(bytes / 1024 / 1024).toFixed(1).replace('.', ',')} MB`
}

const pad = (n: number) => String(n).padStart(2, '0')

/** Lo que conviene saber de la práctica antes de entregar: si es grupal y si ya tiene entregas. */
export function practiceNotes(p: PracticaDeMateria): { grupal: string | null; previa: string | null } {
  const team = grupo(p.historial)
  const grupal = modalidad(p) === 'Grupal'
  const entregas = p.historial.filter((paso): paso is Extract<PasoDePractica, { tipo: 'entrega' }> => paso.tipo === 'entrega')
  // El historial va de la más nueva a la más vieja; sin historial, la lista de prácticas igual dice si hubo una.
  const fecha = entregas[0]?.fecha || p.entrega
  let previa: string | null = null
  if (fecha) {
    const date = /^\d{4}-\d{2}-\d{2}/.test(fecha) ? parseLocal(fecha) : null
    const cuando = date ? ` el ${pad(date.getDate())}/${pad(date.getMonth() + 1)}` : ''
    const numero = entregas.length > 0 ? `${entregas.length + 1}.ª entrega` : 'otra entrega'
    previa = `${grupal ? 'Tu grupo ya entregó' : 'Ya entregaste'}${cuando}. Esto queda como ${numero} y la anterior no se borra.`
  }
  return {
    grupal: grupal ? (team ? `Es grupal: se entrega por el ${team}. Vale para todo el grupo.` : 'Es grupal: la entrega vale para todo tu grupo.') : null,
    previa
  }
}
