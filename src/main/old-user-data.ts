import { cpSync, existsSync, renameSync, rmSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'

/** Nombre de la app hasta la versión 0.1.0: sus datos quedaron en una carpeta con ese nombre. */
const OLD_NAME = 'Notificador Universitario'

/**
 * La primera vez, copia la carpeta de datos de cuando la app se llamaba Notificador
 * Universitario (también la de pruebas). Entera: en Windows la clave que protege los `.bin`
 * está en "Local State", junto a ellos. Se copia aparte y se renombra al final, así una copia
 * cortada no deja datos a medias. Devuelve si copió.
 */
export function copyOldUserData(userData: string): boolean {
  const old = join(dirname(userData), basename(userData).replace('Colmena', OLD_NAME))
  if (old === userData || existsSync(userData) || !existsSync(join(old, 'datos.db'))) return false
  const partial = `${userData}.copiando`
  rmSync(partial, { recursive: true, force: true })
  cpSync(old, partial, { recursive: true })
  renameSync(partial, userData)
  return true
}
