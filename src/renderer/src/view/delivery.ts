/** La práctica que se entrega, como la muestra el diálogo "Entregar práctica". */
export interface DeliveryTarget {
  practica: string
  materia: string
  /** El cierre, como `aaaa-mm-ddThh:mm`, si se conoce con hora. */
  vence: string | null
  /** El formato que el usuario anotó en el recordatorio. */
  formato: string | null
}

/** Por qué no se toma lo que se soltó en la zona, o `null` si es un solo archivo. */
export function dropProblem(count: number, isFolder: boolean): string | null {
  if (count > 1) return 'Soltaste varios archivos. MIeL acepta uno solo por entrega: juntalos en un .zip o elegí uno.'
  if (isFolder) return 'Soltaste una carpeta. Comprimila en un .zip y soltá ese archivo.'
  return null
}

/** El peso de un archivo como se lee en pantalla: "0 bytes", "850 KB", "2,4 MB". */
export function fileSize(bytes: number): string {
  if (bytes < 1024) return bytes === 1 ? '1 byte' : `${bytes} bytes`
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
  return `${(bytes / 1024 / 1024).toFixed(1).replace('.', ',')} MB`
}
