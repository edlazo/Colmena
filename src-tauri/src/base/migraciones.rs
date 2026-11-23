//! El esquema de la base, copiado tal cual de `src/core/db/migrations.ts`: la entrada N lleva la base de
//! la versión N a la N+1. Una migración ya publicada no se edita: los cambios van en una entrada nueva al
//! final, en las dos apps. El test de `base` compara el esquema que dejan con `fixtures/espejo/esquema.sql`.

pub const MIGRACIONES: [&str; 14] = [
    // 1: ajustes sueltos de la app, de a un valor por clave.
    r#"CREATE TABLE ajustes (
     clave TEXT PRIMARY KEY NOT NULL,
     valor TEXT NOT NULL
   ) STRICT;"#,

    // 2: lo que se lee de MIeL. `previo` marca lo que ya estaba la primera vez que se leyó
    // cada sección: no es una novedad. `cambio_el` es la última vez que cambió su contenido.
    r#"CREATE TABLE comisiones (
     id TEXT PRIMARY KEY NOT NULL,
     nombre TEXT NOT NULL,
     codigo TEXT NOT NULL,
     comision TEXT NOT NULL,
     rol TEXT NOT NULL,
     orden INTEGER NOT NULL,
     seguida INTEGER NOT NULL,
     -- Contadores de la página principal la última vez que se leyó cada sección; NULL = nunca.
     mensajes_sin_leer INTEGER,
     foro_sin_leer INTEGER,
     practicas_leidas_el TEXT
   ) STRICT;

   CREATE TABLE mensajes (
     id TEXT PRIMARY KEY NOT NULL,
     comision_id TEXT NOT NULL REFERENCES comisiones (id) ON DELETE CASCADE,
     fecha TEXT NOT NULL,
     remitente TEXT NOT NULL,
     asunto TEXT NOT NULL,
     leido INTEGER NOT NULL,
     adjunto INTEGER NOT NULL,
     de_practica INTEGER NOT NULL,
     previo INTEGER NOT NULL,
     visto_el TEXT NOT NULL
   ) STRICT;
   CREATE INDEX mensajes_por_comision ON mensajes (comision_id, fecha);

   CREATE TABLE foro_temas (
     id TEXT PRIMARY KEY NOT NULL,
     comision_id TEXT NOT NULL REFERENCES comisiones (id) ON DELETE CASCADE,
     titulo TEXT NOT NULL,
     descripcion TEXT NOT NULL,
     publico INTEGER NOT NULL,
     abierto INTEGER NOT NULL,
     mensajes INTEGER NOT NULL,
     ultimo_mensaje TEXT,
     sin_leer INTEGER NOT NULL,
     previo INTEGER NOT NULL,
     visto_el TEXT NOT NULL,
     cambio_el TEXT NOT NULL
   ) STRICT;
   CREATE INDEX foro_temas_por_comision ON foro_temas (comision_id);

   CREATE TABLE practicas (
     comision_id TEXT NOT NULL REFERENCES comisiones (id) ON DELETE CASCADE,
     -- El 0 es "Otras prácticas" y se repite en todas las comisiones.
     id TEXT NOT NULL,
     nombre TEXT NOT NULL,
     unidad TEXT NOT NULL,
     tipo TEXT NOT NULL,
     vencimiento TEXT,
     entrega TEXT,
     correccion TEXT,
     estado TEXT,
     nota TEXT,
     previo INTEGER NOT NULL,
     visto_el TEXT NOT NULL,
     cambio_el TEXT NOT NULL,
     PRIMARY KEY (comision_id, id)
   ) STRICT;

   CREATE TABLE eventos (
     id INTEGER PRIMARY KEY,
     comision_id TEXT REFERENCES comisiones (id) ON DELETE CASCADE,
     fecha TEXT NOT NULL,
     curso TEXT NOT NULL,
     nombre TEXT NOT NULL,
     lugar TEXT NOT NULL,
     horario TEXT NOT NULL,
     previo INTEGER NOT NULL,
     visto_el TEXT NOT NULL,
     -- MIeL no les pone número: un evento se reconoce por estos tres datos.
     UNIQUE (fecha, curso, nombre)
   ) STRICT;"#,

    // 3: registro de cada petición a MIeL. Nunca guarda formularios ni cookies, así que
    // la contraseña no llega acá.
    r#"CREATE TABLE peticiones (
     id INTEGER PRIMARY KEY,
     hora TEXT NOT NULL,
     metodo TEXT NOT NULL,
     pagina TEXT NOT NULL,
     -- ok, error, frenada (el freno no la dejó salir) o cortada.
     resultado TEXT NOT NULL,
     estado INTEGER
   ) STRICT;
   CREATE INDEX peticiones_por_hora ON peticiones (hora);"#,

    // 4: lo que se lee al abrir mensajes y temas. Del foro se guardan solo las publicaciones
    // de docentes. `leido_mensajes` es cuántos mensajes tenía el tema la última vez que la app
    // lo abrió: si cambia, hay publicaciones nuevas.
    r#"ALTER TABLE mensajes ADD COLUMN rol TEXT;
   ALTER TABLE mensajes ADD COLUMN texto TEXT;
   ALTER TABLE foro_temas ADD COLUMN leido_mensajes INTEGER;
   UPDATE foro_temas SET leido_mensajes = mensajes WHERE previo = 1;

   CREATE TABLE foro_publicaciones (
     id TEXT PRIMARY KEY NOT NULL,
     tema_id TEXT NOT NULL REFERENCES foro_temas (id) ON DELETE CASCADE,
     hilo_id TEXT NOT NULL,
     autor TEXT NOT NULL,
     rol TEXT NOT NULL,
     fecha TEXT NOT NULL,
     texto TEXT NOT NULL,
     visto_el TEXT NOT NULL
   ) STRICT;
   CREATE INDEX foro_publicaciones_por_tema ON foro_publicaciones (tema_id, fecha);"#,

    // 5: recordatorios. Los detectados en MIeL anotan de dónde salieron en
    // recordatorio_fuentes; un mismo plazo encontrado en dos lugares queda como uno solo.
    r#"CREATE TABLE recordatorios (
     id INTEGER PRIMARY KEY,
     -- manual o miel.
     origen TEXT NOT NULL,
     -- por_verificar, confirmado, entregado, descartado o vencido.
     estado TEXT NOT NULL,
     titulo TEXT NOT NULL,
     vence TEXT NOT NULL,
     comision_id TEXT REFERENCES comisiones (id) ON DELETE SET NULL,
     practica_id TEXT,
     formato TEXT,
     notas TEXT,
     -- Prórroga detectada: la fecha nueva queda propuesta hasta que el usuario decida.
     propuesta_vence TEXT,
     propuesta_frase TEXT,
     creado_el TEXT NOT NULL,
     cambio_el TEXT NOT NULL
   ) STRICT;
   CREATE INDEX recordatorios_por_vencimiento ON recordatorios (estado, vence);

   CREATE TABLE recordatorio_fuentes (
     recordatorio_id INTEGER NOT NULL REFERENCES recordatorios (id) ON DELETE CASCADE,
     -- mensaje, foro, practica o evento.
     tipo TEXT NOT NULL,
     fuente_id TEXT NOT NULL,
     frase TEXT NOT NULL,
     -- Ruta en MIeL para abrir el texto original.
     enlace TEXT NOT NULL,
     PRIMARY KEY (tipo, fuente_id, recordatorio_id)
   ) STRICT;"#,

    // 6: historial de notificaciones. `clave` identifica de qué es cada una (por ejemplo
    // "entrega:12:1d:2026-10-16T23:59"): la misma novedad nunca se avisa dos veces.
    r#"CREATE TABLE notificaciones (
     id INTEGER PRIMARY KEY,
     clave TEXT NOT NULL UNIQUE,
     -- recordatorio, entrega, prorroga, practica, docente, correccion o freno.
     tipo TEXT NOT NULL,
     titulo TEXT NOT NULL,
     cuerpo TEXT NOT NULL,
     -- Ruta de MIeL relacionada, si la hay.
     enlace TEXT,
     creada_el TEXT NOT NULL,
     leida_el TEXT
   ) STRICT;
   CREATE INDEX notificaciones_por_fecha ON notificaciones (creada_el);"#,

    // 7: historial de cada práctica, de su página de detalle. `detalle_de` es la entrega y la
    // corrección que mostraba la lista la última vez que se abrió el detalle: si cambian, se
    // vuelve a abrir. Lo que ya estaba guardado no se abre: no es una novedad.
    r#"ALTER TABLE practicas ADD COLUMN detalle_de TEXT;
   UPDATE practicas SET detalle_de = COALESCE(entrega, '') || '|' || COALESCE(correccion, '');

   CREATE TABLE practica_historial (
     comision_id TEXT NOT NULL,
     practica_id TEXT NOT NULL,
     -- entrega o correccion.
     tipo TEXT NOT NULL,
     fecha TEXT NOT NULL,
     -- De una entrega: número, archivo, grupo (solo el nombre, nunca los integrantes) y mensaje.
     numero INTEGER,
     archivo TEXT,
     grupo TEXT,
     mensaje TEXT,
     -- De una corrección.
     estado TEXT,
     nota TEXT,
     observaciones TEXT,
     corrector TEXT,
     visto_el TEXT NOT NULL,
     PRIMARY KEY (comision_id, practica_id, tipo, fecha),
     FOREIGN KEY (comision_id, practica_id) REFERENCES practicas (comision_id, id) ON DELETE CASCADE
   ) STRICT;"#,

    // 8: `leido_hasta` es la fecha del último mensaje de un tema la última vez que la app lo dio
    // por leído. Al abrirlo, las publicaciones hasta esa fecha son lo previo: se guardan para
    // verlas en la materia, pero no son novedad.
    r#"ALTER TABLE foro_temas ADD COLUMN leido_hasta TEXT;
   UPDATE foro_temas SET leido_hasta = ultimo_mensaje WHERE leido_mensajes = mensajes;
   ALTER TABLE foro_publicaciones ADD COLUMN previo INTEGER NOT NULL DEFAULT 0;"#,

    // 9: lo previo también se abre, de a poco, para buscar plazos. `abierto_el` es cuándo la app
    // abrió el tema; NULL = nunca. Los que ya abrió se reconocen por tener publicaciones guardadas
    // o por ser nuevos y estar al día.
    r#"ALTER TABLE foro_temas ADD COLUMN abierto_el TEXT;
   UPDATE foro_temas SET abierto_el = visto_el
   WHERE (previo = 0 AND leido_mensajes IS NOT NULL) OR EXISTS (SELECT 1 FROM foro_publicaciones p WHERE p.tema_id = foro_temas.id);"#,

    // 10: entregas que salieron hacia MIeL pero no se pudieron confirmar. Después de cada vuelta se
    // buscan en el historial guardado de la práctica: `entregas_antes` es cuántas mostraba antes de
    // enviar, así que la nueva es una de las de más, con el mismo archivo.
    r#"CREATE TABLE entregas_sin_confirmar (
     comision_id TEXT NOT NULL REFERENCES comisiones (id) ON DELETE CASCADE,
     practica_id TEXT NOT NULL,
     archivo TEXT NOT NULL,
     entregas_antes INTEGER NOT NULL,
     enviada_el TEXT NOT NULL,
     PRIMARY KEY (comision_id, practica_id, enviada_el)
   ) STRICT;"#,

    // 11: el evento de Google Calendar de cada recordatorio. Sin clave foránea a propósito: si el
    // recordatorio se borra, su evento se tiene que borrar en Google. `firma` es lo último que se
    // mandó, para no volver a mandar lo que ya está igual.
    r#"CREATE TABLE calendario_eventos (
     recordatorio_id INTEGER PRIMARY KEY,
     evento_id TEXT NOT NULL,
     firma TEXT NOT NULL
   ) STRICT;"#,

    // 12: el material de cada comisión, de su página de archivos: un renglón por archivo, link o video,
    // con su carpeta y su sección. `orden` es su lugar en la página, para mostrarlo como MIeL.
    // `material_leido_el` es la última vez que se leyó la lista; NULL = nunca.
    r#"ALTER TABLE comisiones ADD COLUMN material_leido_el TEXT;

   CREATE TABLE material (
     comision_id TEXT NOT NULL REFERENCES comisiones (id) ON DELETE CASCADE,
     id TEXT NOT NULL,
     carpeta TEXT NOT NULL,
     carpeta_descripcion TEXT,
     seccion TEXT NOT NULL,
     seccion_descripcion TEXT,
     orden INTEGER NOT NULL,
     -- archivo, link o video.
     tipo TEXT NOT NULL,
     nombre TEXT NOT NULL,
     descripcion TEXT,
     lectura TEXT NOT NULL,
     subida TEXT NOT NULL,
     bytes INTEGER,
     -- Ruta de descarga en MIeL si es un archivo; la dirección completa si es un link o un video.
     url TEXT NOT NULL,
     archivo TEXT,
     visto_el TEXT NOT NULL,
     PRIMARY KEY (comision_id, id)
   ) STRICT;"#,

    // 13: la bajada del material. `bajado_de` es la fecha de subida y el tamaño ("subida|bytes") del
    // archivo que está en la PC; NULL = no se bajó. Si MIeL muestra otros, se vuelve a bajar.
    // `intentos` y `fallo` son los intentos fallidos desde la última bajada y el motivo del último.
    // `material_bajado_el` es cuándo terminó la primera bajada de la materia; NULL = todavía no.
    r#"ALTER TABLE material ADD COLUMN bajado_de TEXT;
   ALTER TABLE material ADD COLUMN intentos INTEGER NOT NULL DEFAULT 0;
   ALTER TABLE material ADD COLUMN fallo TEXT;
   ALTER TABLE comisiones ADD COLUMN material_bajado_el TEXT;"#,

    // 14: `abierto_el` es la primera vez que se abrió el elemento desde Colmena; NULL = sin ver.
    r#"ALTER TABLE material ADD COLUMN abierto_el TEXT;"#,
];
