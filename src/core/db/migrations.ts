/**
 * Esquema de la base de datos. La entrada N lleva la base de la versión N a la N+1.
 * Una migración ya publicada no se edita: los cambios van en una entrada nueva al final.
 */
export const MIGRATIONS: readonly string[] = [
  // 1: ajustes sueltos de la app, de a un valor por clave.
  `CREATE TABLE ajustes (
     clave TEXT PRIMARY KEY NOT NULL,
     valor TEXT NOT NULL
   ) STRICT;`
]
