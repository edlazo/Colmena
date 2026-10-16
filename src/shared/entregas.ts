/** Una opción de un desplegable del formulario de entrega de MIeL. */
export interface OpcionDeEntrega {
  id: string
  nombre: string
}

/** El formulario de entrega de una práctica, leído de MIeL en el momento de entregar. */
export interface FormularioDeEntrega {
  /** Lo que MIeL manda como `codPractica`. */
  codPractica: string
  /** A quién va la entrega, como `APELLIDO, NOMBRE`. El `0` es "Todos los docentes de la comisión". */
  docentes: OpcionDeEntrega[]
  /** MIeL marca sola la casilla "Entrega grupal" cuando la práctica lo es. */
  grupal: boolean
  /** Los grupos que ofrece MIeL: el del alumno y, con `0`, "Otro grupo". Vacío si no se puede entregar en grupo. */
  grupos: OpcionDeEntrega[]
}
