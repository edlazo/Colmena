export interface Credentials {
  usuario: string
  clave: string
}

/** Guarda usuario y contraseña encriptados. Nunca en texto plano. */
export interface CredentialStore {
  load(): Promise<Credentials | null>
  save(credentials: Credentials): Promise<void>
  clear(): Promise<void>
}
