/**
 * `aaaa-mm-ddThh:mm` en hora local: el formato de `recordatorios.vence`. Todo lo que se compara
 * con esa columna sale de acá, para que los formatos no se separen.
 */
export function localStamp(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`
}
