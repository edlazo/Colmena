# Colmena

App de escritorio que junta en un solo lugar lo que un estudiante tiene en MIeL (prácticas, mensajes de docentes y foros de todas sus materias), le avisa de las fechas de entrega y, más adelante, le permite entregar.

## Lenguaje

### MIeL y la cursada

**MIeL**:
El campus virtual de la universidad, de donde Colmena lee todo. Colmena no es una app oficial de MIeL.
_Evitar_: campus, plataforma, sitio

**Materia**:
Una asignatura de la carrera, por ejemplo Matemática Discreta.
_Evitar_: curso, asignatura

**Comisión**:
La cursada concreta de una materia en la que está inscripto el estudiante, con su número en MIeL. Una materia se cursa en una sola comisión a la vez.
_Evitar_: curso, grupo

**Materia seguida**:
Una comisión que el estudiante eligió seguir: Colmena lee sus mensajes, foros y prácticas. Las que no tienen código de materia (por ejemplo Tutorías) empiezan sin seguir.

**Docente**:
Quien publica o escribe en una comisión con un rol que no es de alumno; en MIeL suele figurar como Tutor/a.
_Evitar_: profesor, tutor (como término general)

**Práctica**:
Un trabajo que MIeL publica en una comisión para entregar, con su vencimiento, estado y nota.
_Evitar_: TP, actividad, tarea (como términos generales)

**Entrega**:
Tiene dos sentidos, y el contexto dice cuál. Como acción, el archivo enviado a MIeL para una práctica: puede haber varias (1.ª entrega, 2.ª entrega) y la anterior no se borra. Como fecha, el cierre que sigue un recordatorio, como en "próximas entregas".

**Modo simulación**:
Un ajuste de Colmena, en Cuenta, con el que una entrega hace todos los pasos menos el envío: no llega nada a MIeL. Empieza prendido.

**Corrección**:
La devolución de un docente sobre una entrega: cambia el estado de la práctica (por ejemplo VISTO) o le pone nota.

**Historial de la práctica**:
Las entregas y correcciones de una práctica, de la más nueva a la más vieja, con las observaciones del docente. Colmena lo lee del detalle de la práctica en MIeL cuando cambia su entrega o su corrección. De una entrega grupal guarda solo el nombre del grupo, nunca los integrantes.
_Evitar_: historial a secas (ese es el de las notificaciones)

**Mensaje**:
Un mensaje de la bandeja de entrada de MIeL de una comisión. Nunca un aviso de Colmena.
_Evitar_: mail, correo

**Tema**:
Una conversación del foro de una comisión.
_Evitar_: hilo, post

**Publicación**:
Cada texto dentro de un tema. Colmena solo guarda las de docentes.
_Evitar_: post, respuesta, comentario

### Recordatorios

**Recordatorio**:
Una fecha límite de entrega que Colmena sigue para avisar a tiempo. Puede salir de MIeL o crearlo el estudiante.
_Evitar_: alarma, deadline, vencimiento (para el recordatorio en sí)

**Fecha detectada**:
Un plazo que Colmena encontró en un mensaje, una publicación, una práctica, las observaciones de una corrección o el calendario de MIeL, y que todavía no se confirmó.

**Fuente**:
De dónde salió un recordatorio detectado: la frase original y el lugar de MIeL donde está. Un recordatorio puede tener varias fuentes.

**Por verificar**:
Estado de un recordatorio detectado que el estudiante todavía no confirmó. No genera avisos.

**Confirmado**:
Estado de un recordatorio que el estudiante aceptó o creó: genera avisos antes del cierre.

**Entregado**:
Estado de un recordatorio cuya práctica ya tiene una entrega en MIeL, o que el estudiante marcó como entregado por otro compañero del grupo.

**Vencido**:
Estado de un recordatorio confirmado cuya fecha pasó sin entrega.

**Descartado**:
Estado de un recordatorio detectado que el estudiante decidió no seguir. No vuelve a crearse.

**Prórroga**:
Un cambio de fecha de un recordatorio que Colmena detectó en MIeL y que queda propuesto hasta que el estudiante lo acepte o lo ignore.
_Evitar_: extensión, postergación

### Sincronización

**Sincronización**:
Leer MIeL para traer lo nuevo de las materias seguidas. Solo lee: nunca escribe en MIeL, salvo marcar como leído lo que abre.

**Vuelta**:
Una pasada de sincronización. Empieza por la página principal y solo entra a las secciones cuyo contador cambió.
_Evitar_: ronda, ciclo, sync

**Revisión completa**:
La parte de una vuelta que lee prácticas y calendario, que no tienen contador. Se hace unas pocas veces por día.

**Horario de sincronización**:
La franja en la que Colmena sincroniza sola: de 07:00 a 23:00, con pausas cerca de las 13, 17 y 21. Fuera de ella está en pausa por horario.

**Freno de emergencia**:
El mecanismo que detiene todo pedido a MIeL cuando algo anda mal (credenciales rechazadas, MIeL caído, demasiados pedidos) o cuando el estudiante toca Detener todo. Sigue activo aunque se cierre la app, hasta que se reanude.
_Evitar_: pausa (para el freno)

**Pausa por errores**:
Una espera corta y automática después de varios errores seguidos con MIeL. A diferencia del freno, se levanta sola.

**Lo previo**:
Lo que ya estaba en MIeL la primera vez que Colmena leyó una sección. Queda como punto de partida y nunca cuenta como novedad, pero lo de la última semana se abre de a poco para buscar plazos: los mensajes abiertos quedan como leídos en MIeL.

### Avisos

**Novedad**:
Algo que llegó a MIeL desde la última vez: un mensaje o publicación de un docente, una práctica nueva, una corrección, una fecha detectada o una prórroga.

**Notificación**:
El registro de que Colmena avisó algo. Las notificaciones forman el historial, que se guarda 30 días.

**Aviso de Windows**:
Una notificación mostrada por el sistema, fuera de la ventana de Colmena.
_Evitar_: toast, popup

**Aviso en la app**:
Una notificación mostrada dentro de la ventana de Colmena, abajo a la derecha, que se va sola.
_Evitar_: mensaje breve, toast, snackbar

**Mientras no estabas**:
El resumen de las novedades que llegaron desde la última vez que se escondió la ventana o se salió de Colmena. Minimizar no cuenta.
_Evitar_: mientras estuvo cerrada (cerrar la ventana no cierra Colmena)

### Cuenta y desarrollo

**Cuenta**:
El usuario de MIeL con el que está conectada Colmena. Los datos locales pertenecen a una sola cuenta; si entra otra, empiezan vacíos.

**MIeL falso**:
Un servidor local que imita a MIeL con datos inventados, para probar sin tocar el sitio real.

**Muestras**:
Páginas reales de MIeL guardadas en la PC del desarrollador para probar la lectura. Tienen datos personales y nunca se suben al repositorio.
