import type { AuthState } from '../../../shared/auth'

/** Partículas que van en minúscula dentro de un nombre: "de la Ficción". */
const PARTICLES = new Set(['de', 'del', 'la', 'las', 'los', 'y'])

const titleCase = (words: string) =>
  words
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .map((w, i) => (i > 0 && PARTICLES.has(w) ? w : w[0]!.toUpperCase() + w.slice(1)))
    .join(' ')

/** "FICCION, ALUMNO BRUNO" (como lo escribe MIeL) → "Alumno Bruno Ficcion". */
export function displayName(nombre: string): string {
  const [apellido, nombres] = nombre.split(',', 2).map((part) => part.trim())
  return nombres ? `${titleCase(nombres)} ${titleCase(apellido!)}` : titleCase(nombre)
}

/** Cómo se muestra la cuenta: el nombre de la persona si ya se leyó; si no, el usuario de MIeL. */
export function accountName(auth: Extract<AuthState, { status: 'signedIn' | 'offline' }>): string {
  return auth.nombre ? displayName(auth.nombre) : auth.usuario
}

/** Dos letras para el avatar, de la primera y la última palabra: "Alumno Bruno Ficcion" → "AF"; sin separador, las dos primeras. */
export function initials(usuario: string): string {
  const parts = usuario.split(/[.\s_-]+/).filter(Boolean)
  const letters = parts.length > 1 ? parts[0]![0]! + parts[parts.length - 1]![0]! : usuario.slice(0, 2)
  return letters.toUpperCase()
}
