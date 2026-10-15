/** Datos locales que pertenecen a una cuenta de MIeL: lo descargado y los recordatorios. */
export interface AccountData {
  /** Deja los datos a nombre de `usuario`. Si eran de otra cuenta, los borra antes. */
  claim(usuario: string): Promise<void>
  /** Borra todos los datos locales. */
  wipe(): Promise<void>
  /** El nombre de la persona como lo muestra MIeL, si ya se leyó. */
  nombre(): string | null
}
