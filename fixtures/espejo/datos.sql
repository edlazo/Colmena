-- Una base de prueba inventada para comparar las consultas del espejo con las de la app de Electron
-- (ver tests/consultas-espejo.test.ts). Las dos la leen "ahora" el 14/10/2026 a las 15:00 UTC. Los
-- vencimientos son en hora local y quedan a más de un día de esa fecha: el resultado es el mismo en
-- cualquier huso horario. Cada sentencia termina en punto y coma al final de la línea.

INSERT INTO ajustes (clave, valor) VALUES ('app_cerrada_el', '2026-10-12T20:00:00.000Z');

INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES
  ('1001', 'Matemática Discreta', '3621', '01-1300', 'Alumno/a', 0, 1),
  ('1002', 'Programación Inicial', '3622', '02-1400', 'Alumno/a', 1, 0);

INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, correccion, estado, nota, previo, visto_el, cambio_el) VALUES
  ('1001', '0', 'Consultas', 'General', 'Foro', NULL, NULL, NULL, NULL, NULL, 0, '2026-10-13T09:00:00.000Z', '2026-10-13T09:00:00.000Z'),
  ('1001', '501', 'TP 1 grupal', 'Unidad 1', 'Entrega', '2026-10-20T23:59', '2026-10-10T18:30', '2026-10-13T10:00', 'Aprobado', '8', 0, '2026-10-05T12:00:00.000Z', '2026-10-13T13:00:00.000Z'),
  ('1001', '502', 'TP 2', 'Unidad 2', 'Entrega', '2026-10-25T23:59', NULL, NULL, NULL, NULL, 0, '2026-10-13T09:00:00.000Z', '2026-10-13T09:00:00.000Z'),
  ('1002', '601', 'Ejercicios', 'Unidad 1', 'Cuestionario', '2026-10-30T23:59', NULL, NULL, NULL, NULL, 1, '2026-10-13T09:00:00.000Z', '2026-10-13T09:00:00.000Z');

INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector, visto_el) VALUES
  ('1001', '501', 'entrega', '2026-10-10T18:30', 1, 'tp1.pdf', 'Grupo 3', 'Va la entrega del grupo.', NULL, NULL, NULL, NULL, '2026-10-10T21:40:00.000Z'),
  ('1001', '501', 'correccion', '2026-10-13T10:00', NULL, NULL, NULL, NULL, 'Aprobado', '8', 'Bien resuelto.', 'Ficción, Beatriz', '2026-10-13T13:00:00.000Z');

INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto) VALUES
  ('m1', '1001', '2026-10-13T09:12:00', 'Ficción, Beatriz', 'Cambio de fecha del TP 2', 0, 0, 0, 0, '2026-10-13T12:15:00.000Z', 'Tutor/a', 'El TP 2 se entrega el 25/10.'),
  ('m2', '1001', '2026-10-13T10:00:00', 'Ficción, Alumna', 'Pregunta', 1, 0, 0, 0, '2026-10-13T13:20:00.000Z', 'Alumno/a', 'Alguien tiene el apunte?'),
  ('m3', '1001', '2026-10-11T07:30:00', 'Ficción, Damián', 'Material de la unidad 2', 0, 1, 0, 0, '2026-10-11T08:00:00.000Z', NULL, NULL),
  ('m4', '1002', '2026-10-09T15:00:00', 'Ficción, Fabián', 'Bienvenida', 1, 0, 0, 1, '2026-10-09T18:00:00.000Z', 'Profesor/a', 'Bienvenidos a la materia.'),
  ('m5', '1001', '2026-09-28T11:00:00', 'Ficción, Beatriz', 'Horario de consulta', 1, 0, 0, 0, '2026-09-28T14:00:00.000Z', 'Tutor/a', 'Los martes a las 18.');

INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el) VALUES
  ('t1', '1001', 'Consultas TP 1', 'Dudas sobre el primer trabajo', 1, 1, 3, '2026-10-12T16:40:00', 0, 0, '2026-10-12T19:00:00.000Z', '2026-10-12T19:00:00.000Z');

INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el, previo) VALUES
  ('f1', 't1', 'h1', 'Ficción, Damián', 'Profesor/a', '2026-10-12T16:40:00', 'Pueden entregar en grupos de 3.', '2026-10-12T19:00:00.000Z', 0),
  ('f2', 't1', 'h1', 'Ficción, Damián', 'Profesor/a', '2026-10-06T10:00:00', 'Abro el tema de consultas.', '2026-10-06T13:00:00.000Z', 0);

INSERT INTO eventos (id, comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el) VALUES
  (1, '1001', '2026-10-22', 'Matemática Discreta', 'Primer parcial', 'Aula 214', '18:00 a 20:00', 0, '2026-10-01T12:00:00.000Z'),
  (2, '1001', '2026-11-19', 'Matemática Discreta', 'Recuperatorio', 'Aula 214', '18:00 a 20:00', 0, '2026-10-01T12:00:00.000Z');

INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, formato, notas, propuesta_vence, propuesta_frase, creado_el, cambio_el) VALUES
  (1, 'miel', 'confirmado', 'Entrega TP 2', '2026-10-25T23:59', '1001', '502', 'pdf', NULL, NULL, NULL, '2026-10-01T10:00', '2026-10-01T10:00'),
  (2, 'miel', 'por_verificar', 'Entregar el resumen', '2026-10-18T20:00', '1001', NULL, NULL, NULL, NULL, NULL, '2026-10-13T09:15', '2026-10-13T09:15'),
  (3, 'miel', 'por_verificar', 'Traer los ejercicios', '2026-10-13T18:00', '1001', NULL, NULL, NULL, NULL, NULL, '2026-10-12T16:45', '2026-10-12T16:45'),
  (4, 'miel', 'entregado', 'TP 1 grupal', '2026-10-20T23:59', '1001', '501', 'pdf', NULL, NULL, NULL, '2026-10-01T10:00', '2026-10-10T18:30'),
  (5, 'manual', 'confirmado', 'Estudiar para el parcial', '2026-10-21T09:00', '1002', NULL, NULL, 'Capítulos 1 a 3', '2026-10-28T09:00', 'Se pasa al 28.', '2026-10-02T10:00', '2026-10-02T10:00'),
  (6, 'miel', 'descartado', 'Un aviso descartado', '2026-10-19T10:00', '1001', NULL, NULL, NULL, NULL, NULL, '2026-10-03T10:00', '2026-10-03T10:00'),
  (7, 'miel', 'vencido', 'TP 0', '2026-10-05T23:59', '1001', NULL, NULL, NULL, '2026-10-16T23:59', 'Lo reciben hasta el 16.', '2026-09-20T10:00', '2026-10-06T00:00'),
  (8, 'miel', 'por_verificar', 'Rehacer el punto 3 del TP 1', '2026-10-23T23:59', '1001', '501', NULL, NULL, NULL, NULL, '2026-10-13T13:00', '2026-10-13T13:00'),
  (9, 'manual', 'confirmado', 'Turno médico', '2026-10-17T08:00', NULL, NULL, NULL, NULL, NULL, NULL, '2026-10-05T10:00', '2026-10-05T10:00'),
  (10, 'miel', 'confirmado', 'Entrega final', '2026-11-30T23:59', '1002', NULL, 'zip', NULL, NULL, NULL, '2026-10-01T10:00', '2026-10-01T10:00');

INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace) VALUES
  (2, 'mensaje', 'm1', 'Mandan el resumen el 18.', '/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/m1'),
  (3, 'foro', 'f1', 'Traigan los ejercicios resueltos.', '/forov2/mensajes/comision/1001/tema/t1'),
  (8, 'correccion', '1001/501/2026-10-13T10:00', 'Rehacer el punto 3.', '/portafolio/entregas/comision/1001/id/501'),
  (8, 'mensaje', 'm1', 'Otra fuente, que no se muestra.', '/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/m1');

INSERT INTO notificaciones (id, clave, tipo, titulo, cuerpo, enlace, creada_el, leida_el) VALUES
  (1, 'recordatorio:1', 'recordatorio', 'Nuevo recordatorio', 'Entrega TP 2, el 25/10', '/recordatorios', '2026-10-12T10:00:00.000Z', '2026-10-12T11:00:00.000Z'),
  (2, 'docente:m1', 'docente', 'Mensaje de Ficción, Beatriz', 'Cambio de fecha del TP 2', '/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/m1', '2026-10-13T12:15:00.000Z', NULL),
  (3, 'correccion:1001:501', 'correccion', 'Corrección de TP 1 grupal', 'Aprobado, nota 8', NULL, '2026-10-13T12:15:00.000Z', NULL);
