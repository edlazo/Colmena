//! La pantalla de materias: la lista y todo lo que la app guardó de una materia, leídas de la base del modo. Son las
//! consultas de `src/core/materias/materias-service.ts`, con el mismo resultado (`src/shared/materias.ts`). Seguir o
//! dejar de seguir una materia cambia la base: no va en el espejo.

use std::collections::HashMap;

use chrono::{DateTime, FixedOffset};
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::base::{Base, ErrorDeBase};
use crate::panel::{enlace_de_practica, es_docente, sello_local};

type Resultado<T> = rusqlite::Result<T>;

#[derive(Debug, PartialEq, Serialize)]
pub struct Proxima {
    titulo: String,
    vence: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Resumen {
    id: String,
    nombre: String,
    codigo: String,
    comision: String,
    seguida: bool,
    pendientes: i64,
    proxima: Option<Proxima>,
}

/// Un paso del historial de una práctica: una entrega o una corrección.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum Paso {
    Entrega {
        fecha: String,
        numero: Option<i64>,
        archivo: Option<String>,
        grupo: Option<String>,
        mensaje: Option<String>,
    },
    Correccion {
        fecha: String,
        estado: Option<String>,
        nota: Option<String>,
        observaciones: Option<String>,
        corrector: Option<String>,
    },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Practica {
    id: String,
    nombre: String,
    unidad: String,
    tipo: String,
    vencimiento: Option<String>,
    entrega: Option<String>,
    correccion: Option<String>,
    estado: Option<String>,
    nota: Option<String>,
    historial: Vec<Paso>,
    enlace: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Mensaje {
    id: String,
    fecha: String,
    remitente: String,
    rol: Option<String>,
    asunto: String,
    texto: Option<String>,
    enlace: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Publicacion {
    id: String,
    tema: String,
    autor: String,
    fecha: String,
    texto: String,
    enlace: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Evento {
    fecha: String,
    nombre: String,
    lugar: String,
    horario: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recordatorio {
    id: i64,
    titulo: String,
    vence: String,
    estado: String,
    practica_id: Option<String>,
    formato: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Detalle {
    #[serde(flatten)]
    resumen: Resumen,
    practicas: Vec<Practica>,
    mensajes: Vec<Mensaje>,
    publicaciones: Vec<Publicacion>,
    eventos: Vec<Evento>,
    recordatorios: Vec<Recordatorio>,
}

/// Un número de comisión, como lo valida `isMielId` en la app de Electron.
pub fn es_id_de_miel(id: &str) -> bool {
    (1..=12).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

pub fn lista(base: &Connection, ahora: DateTime<FixedOffset>) -> Resultado<Vec<Resumen>> {
    resumenes(base, ahora, None)
}

/// `None` si la comisión ya no está, por ejemplo porque terminó el cuatrimestre.
pub fn detalle(base: &Connection, ahora: DateTime<FixedOffset>, id: &str) -> Resultado<Option<Detalle>> {
    let Some(resumen) = resumenes(base, ahora, Some(id))?.pop() else {
        return Ok(None);
    };
    let mut eventos =
        base.prepare("SELECT fecha, nombre, lugar, horario FROM eventos WHERE comision_id = ? ORDER BY fecha, horario")?;
    let mut recordatorios = base.prepare(
        "SELECT id, titulo, vence, estado, practica_id, formato FROM recordatorios
         WHERE comision_id = ? AND estado <> 'descartado' ORDER BY vence",
    )?;
    Ok(Some(Detalle {
        resumen,
        practicas: practicas(base, id)?,
        mensajes: mensajes(base, id)?,
        publicaciones: publicaciones(base, id)?,
        eventos: eventos
            .query_map([id], |f| Ok(Evento { fecha: f.get(0)?, nombre: f.get(1)?, lugar: f.get(2)?, horario: f.get(3)? }))?
            .collect::<Resultado<_>>()?,
        recordatorios: recordatorios
            .query_map([id], |f| {
                Ok(Recordatorio {
                    id: f.get(0)?,
                    titulo: f.get(1)?,
                    vence: f.get(2)?,
                    estado: f.get(3)?,
                    practica_id: f.get(4)?,
                    formato: f.get(5)?,
                })
            })?
            .collect::<Resultado<_>>()?,
    }))
}

/// Sigue o deja de seguir una materia, como `follow` de `MateriasService`. Al volver a seguirla, lo que tenga en ese
/// momento cuenta como punto de partida, igual que la primera vez: no llueven avisos de lo viejo.
pub fn seguir(base: &mut Base, id: &str, seguida: bool) -> Result<(), ErrorDeBase> {
    base.escribir(|tx| {
        tx.execute(
            "UPDATE comisiones
             SET seguida = ?1,
                 mensajes_sin_leer = CASE WHEN ?1 THEN NULL ELSE mensajes_sin_leer END,
                 foro_sin_leer = CASE WHEN ?1 THEN NULL ELSE foro_sin_leer END,
                 practicas_leidas_el = CASE WHEN ?1 THEN NULL ELSE practicas_leidas_el END
             WHERE id = ?2 AND seguida <> ?1",
            params![seguida, id],
        )
    })?;
    Ok(())
}

/// ¿Es una ruta dentro de MIeL que se puede abrir en el navegador? Solo letras, números y separadores, sin ".." ni
/// "//", como `isMielPath` (`src/core/miel/links.ts`): nunca otra dirección.
pub fn es_ruta_de_miel(ruta: &str) -> bool {
    ruta.len() <= 300
        && ruta.starts_with('/')
        && ruta.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'/' | b'.'))
        && !ruta.contains("..")
        && !ruta.contains("//")
}

/// Todas las materias, o solo la de `id`, con sus recordatorios pendientes en una sola consulta.
fn resumenes(base: &Connection, ahora: DateTime<FixedOffset>, id: Option<&str>) -> Resultado<Vec<Resumen>> {
    // Con MIN(), SQLite toma `titulo` de la misma fila que la fecha más próxima.
    let mut consulta = base.prepare(
        "SELECT c.id, c.nombre, c.codigo, c.comision, c.seguida, COUNT(r.id), MIN(r.vence), r.titulo
         FROM comisiones c
         LEFT JOIN recordatorios r ON r.comision_id = c.id AND r.estado IN ('por_verificar', 'confirmado') AND r.vence > ?1
         WHERE ?2 IS NULL OR c.id = ?2
         GROUP BY c.id ORDER BY c.orden",
    )?;
    consulta
        .query_map(params![sello_local(ahora), id], |f| {
            let vence: Option<String> = f.get(6)?;
            let titulo: Option<String> = f.get(7)?;
            Ok(Resumen {
                id: f.get(0)?,
                nombre: f.get(1)?,
                codigo: f.get(2)?,
                comision: f.get(3)?,
                seguida: f.get::<_, i64>(4)? == 1,
                pendientes: f.get(5)?,
                proxima: vence.zip(titulo).map(|(vence, titulo)| Proxima { titulo, vence }),
            })
        })?
        .collect()
}

fn practicas(base: &Connection, comision: &str) -> Resultado<Vec<Practica>> {
    let mut pasos: HashMap<String, Vec<Paso>> = HashMap::new();
    let mut historial = base.prepare(
        "SELECT practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector
         FROM practica_historial WHERE comision_id = ? ORDER BY fecha DESC",
    )?;
    let filas = historial.query_map([comision], |f| {
        let tipo: String = f.get(1)?;
        let paso = if tipo == "entrega" {
            Paso::Entrega { fecha: f.get(2)?, numero: f.get(3)?, archivo: f.get(4)?, grupo: f.get(5)?, mensaje: f.get(6)? }
        } else {
            Paso::Correccion {
                fecha: f.get(2)?,
                estado: f.get(7)?,
                nota: f.get(8)?,
                observaciones: f.get(9)?,
                corrector: f.get(10)?,
            }
        };
        Ok((f.get::<_, String>(0)?, paso))
    })?;
    for fila in filas {
        let (practica, paso) = fila?;
        pasos.entry(practica).or_default().push(paso);
    }

    let mut consulta = base.prepare(
        "SELECT id, nombre, unidad, tipo, vencimiento, entrega, correccion, estado, nota
         FROM practicas WHERE comision_id = ? ORDER BY rowid",
    )?;
    consulta
        .query_map([comision], |f| {
            let id: String = f.get(0)?;
            Ok(Practica {
                historial: pasos.remove(&id).unwrap_or_default(),
                enlace: enlace_de_practica(comision, &id),
                id,
                nombre: f.get(1)?,
                unidad: f.get(2)?,
                tipo: f.get(3)?,
                vencimiento: f.get(4)?,
                entrega: f.get(5)?,
                correccion: f.get(6)?,
                estado: f.get(7)?,
                nota: f.get(8)?,
            })
        })?
        .collect()
}

/// Solo de docentes. Uno sin abrir todavía no tiene rol: casi todos son de docentes, así que se muestra.
fn mensajes(base: &Connection, comision: &str) -> Resultado<Vec<Mensaje>> {
    let mut consulta = base.prepare(
        "SELECT id, fecha, remitente, rol, asunto, texto FROM mensajes WHERE comision_id = ? ORDER BY fecha DESC, id DESC",
    )?;
    let todos = consulta
        .query_map([comision], |f| {
            let id: String = f.get(0)?;
            Ok(Mensaje {
                enlace: format!("/mensajeria/verEntrada/comision/{comision}/pag/1/from/entrada/id/{id}"),
                id,
                fecha: f.get(1)?,
                remitente: f.get(2)?,
                rol: f.get(3)?,
                asunto: f.get(4)?,
                texto: f.get(5)?,
            })
        })?
        .collect::<Resultado<Vec<_>>>()?;
    Ok(todos.into_iter().filter(|m| m.rol.as_deref().is_none_or(es_docente)).collect())
}

/// Del foro solo se guardan las publicaciones de docentes.
fn publicaciones(base: &Connection, comision: &str) -> Resultado<Vec<Publicacion>> {
    let mut consulta = base.prepare(
        "SELECT p.id, t.titulo, p.autor, p.fecha, p.texto, t.id
         FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id
         WHERE t.comision_id = ? ORDER BY p.fecha DESC",
    )?;
    consulta
        .query_map([comision], |f| {
            let tema: String = f.get(5)?;
            Ok(Publicacion {
                id: f.get(0)?,
                tema: f.get(1)?,
                autor: f.get(2)?,
                fecha: f.get(3)?,
                texto: f.get(4)?,
                enlace: format!("/forov2/mensajes/comision/{comision}/tema/{tema}"),
            })
        })?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    /// Miércoles 14/10/2026, 12:00 en Buenos Aires.
    fn ahora() -> DateTime<FixedOffset> {
        FixedOffset::west_opt(3 * 3600).unwrap().with_ymd_and_hms(2026, 10, 14, 12, 0, 0).unwrap()
    }

    fn base() -> Connection {
        let base = Connection::open_in_memory().unwrap();
        base.execute_batch(include_str!("../../fixtures/espejo/esquema.sql")).unwrap();
        base.execute_batch(
            "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el)
             VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1, 0, 2, '2026-10-14T10:00:00.000Z'),
                    ('9001', 'Tutorías-DIIT', 'TUTO_DEP', '01', 'Alumno/a', 1, 0, NULL, NULL, NULL);",
        )
        .unwrap();
        base
    }

    fn recordatorio(base: &Connection, titulo: &str, vence: &str, estado: &str) {
        base.execute(
            "INSERT INTO recordatorios (origen, estado, titulo, vence, comision_id, creado_el, cambio_el)
             VALUES ('miel', ?, ?, ?, '1001', '2026-10-01T10:00', '2026-10-01T10:00')",
            [estado, titulo, vence],
        )
        .unwrap();
    }

    /// La materia 1001 con prácticas, historial, mensajes, foro, eventos y recordatorios inventados.
    fn base_con_detalle() -> Connection {
        let base = base();
        base.execute_batch(
            "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, entrega, correccion, estado, nota, previo, visto_el, cambio_el)
             VALUES ('1001', '90001', 'Guía 2', 'Unidad 2', 'Obligatoria', '2026-10-03T21:05:40', '2026-10-06T18:30:00', 'A CORREGIR', '4', 0, 'x', 'x'),
                    ('1001', '0', 'Otras prácticas', '', 'Opcional', NULL, NULL, NULL, NULL, 1, 'x', 'x');
             INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector, visto_el)
             VALUES ('1001', '90001', 'entrega', '2026-10-03T21:05:40', 1, 'tp.pdf', 'Grupo 03', NULL, NULL, NULL, NULL, NULL, 'x'),
                    ('1001', '90001', 'correccion', '2026-10-06T18:30:00', NULL, NULL, NULL, NULL, 'A CORREGIR', '4', 'Falta el 3.', 'DOCENTE, ANA', 'x');
             INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto)
             VALUES ('70001', '1001', '2026-10-01', 'Docente, Ana', 'Bienvenida', 1, 0, 0, 1, 'x', 'Tutor/a', 'Hola'),
                    ('70002', '1001', '2026-10-02', 'ALUMNO, BETO', 'Consulta', 1, 0, 0, 0, 'x', 'Alumno/a', 'Una duda'),
                    ('70003', '1001', '2026-10-03', 'Docente, Ana', 'Parcial', 0, 0, 0, 0, 'x', NULL, NULL);
             INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el)
             VALUES ('80001', '1001', 'Consultas', '', 1, 1, 1, NULL, 0, 0, 'x', 'x');
             INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el)
             VALUES ('91', '80001', '91', 'Docente, Ana', 'Tutor/a', '2026-10-02T09:00:00', 'El parcial es el 30/10.', 'x');
             INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
             VALUES ('1001', '2026-10-30', 'Álgebra', 'Primer parcial', 'Aula 12', '19:00', 1, 'x'),
                    (NULL, '2026-10-12', 'Calendario personal', 'Feriado', '', '', 1, 'x');",
        )
        .unwrap();
        recordatorio(&base, "TP 1", "2026-10-17T23:59", "confirmado");
        recordatorio(&base, "Descartado", "2026-10-18T23:59", "descartado");
        base
    }

    #[test]
    fn la_lista_va_en_el_orden_de_miel_con_lo_pendiente_y_lo_mas_proximo() {
        let base = base();
        recordatorio(&base, "TP 2", "2026-10-24T23:59", "confirmado");
        recordatorio(&base, "TP 1", "2026-10-17T23:59", "por_verificar");
        recordatorio(&base, "Ya pasó", "2026-10-10T23:59", "confirmado");
        recordatorio(&base, "Entregado", "2026-10-20T23:59", "entregado");

        assert_eq!(
            serde_json::to_value(lista(&base, ahora()).unwrap()).unwrap(),
            json!([
                { "id": "1001", "nombre": "Álgebra", "codigo": "2001", "comision": "01-1300", "seguida": true, "pendientes": 2,
                  "proxima": { "titulo": "TP 1", "vence": "2026-10-17T23:59" } },
                { "id": "9001", "nombre": "Tutorías-DIIT", "codigo": "TUTO_DEP", "comision": "01", "seguida": false, "pendientes": 0,
                  "proxima": null }
            ])
        );
    }

    #[test]
    fn las_practicas_traen_su_historial_de_la_mas_nueva_a_la_mas_vieja() {
        let detalle = serde_json::to_value(detalle(&base_con_detalle(), ahora(), "1001").unwrap()).unwrap();
        assert_eq!(
            detalle["practicas"][0],
            json!({
                "id": "90001", "nombre": "Guía 2", "unidad": "Unidad 2", "tipo": "Obligatoria", "vencimiento": null,
                "entrega": "2026-10-03T21:05:40", "correccion": "2026-10-06T18:30:00", "estado": "A CORREGIR", "nota": "4",
                "historial": [
                    { "tipo": "correccion", "fecha": "2026-10-06T18:30:00", "estado": "A CORREGIR", "nota": "4",
                      "observaciones": "Falta el 3.", "corrector": "DOCENTE, ANA" },
                    { "tipo": "entrega", "fecha": "2026-10-03T21:05:40", "numero": 1, "archivo": "tp.pdf", "grupo": "Grupo 03",
                      "mensaje": null }
                ],
                "enlace": "/portafolio/entregas/comision/1001/id/90001"
            })
        );
        assert_eq!((detalle["practicas"][1]["id"].clone(), detalle["practicas"][1]["historial"].clone()), (json!("0"), json!([])));
    }

    #[test]
    fn los_mensajes_son_de_docentes_aunque_no_se_hayan_abierto_y_nunca_de_alumnos() {
        let detalle = detalle(&base_con_detalle(), ahora(), "1001").unwrap().unwrap();
        let mensajes: Vec<_> = detalle.mensajes.iter().map(|m| (m.id.as_str(), m.texto.as_deref())).collect();
        assert_eq!(mensajes, [("70003", None), ("70001", Some("Hola"))]);
    }

    #[test]
    fn trae_las_publicaciones_del_foro_los_eventos_y_los_recordatorios() {
        let base = base_con_detalle();
        base.execute("UPDATE recordatorios SET practica_id = '90001', formato = 'PDF' WHERE titulo = 'TP 1'", []).unwrap();
        let detalle = serde_json::to_value(detalle(&base, ahora(), "1001").unwrap()).unwrap();

        assert_eq!(
            detalle["publicaciones"],
            json!([{ "id": "91", "tema": "Consultas", "autor": "Docente, Ana", "fecha": "2026-10-02T09:00:00",
                     "texto": "El parcial es el 30/10.", "enlace": "/forov2/mensajes/comision/1001/tema/80001" }])
        );
        assert_eq!(detalle["eventos"], json!([{ "fecha": "2026-10-30", "nombre": "Primer parcial", "lugar": "Aula 12", "horario": "19:00" }]));
        assert_eq!(detalle["recordatorios"].as_array().unwrap().len(), 1);
        assert_eq!(detalle["recordatorios"][0]["titulo"], "TP 1");
        assert_eq!((&detalle["recordatorios"][0]["practicaId"], &detalle["recordatorios"][0]["formato"]), (&json!("90001"), &json!("PDF")));
    }

    #[test]
    fn el_detalle_lleva_los_datos_del_resumen() {
        let detalle = serde_json::to_value(detalle(&base_con_detalle(), ahora(), "1001").unwrap()).unwrap();
        assert_eq!((&detalle["nombre"], &detalle["pendientes"]), (&json!("Álgebra"), &json!(1)));
    }

    #[test]
    fn una_comision_que_ya_no_esta_no_tiene_detalle() {
        assert_eq!(detalle(&base(), ahora(), "1234").unwrap(), None);
    }

    #[test]
    fn solo_acepta_numeros_de_comision_como_los_de_miel() {
        assert!(es_id_de_miel("1001"));
        assert!(es_id_de_miel("123456789012"));
        assert!(!es_id_de_miel(""));
        assert!(!es_id_de_miel("1234567890123"));
        assert!(!es_id_de_miel("10a1"));
        assert!(!es_id_de_miel("1001 OR 1=1"));
        assert!(!es_id_de_miel("١٢٣"));
    }

    /// Una base propia con las dos materias de `base`, ya leídas.
    fn base_propia(nombre: &str) -> (Base, std::path::PathBuf) {
        let carpeta = std::env::temp_dir().join(format!("colmena-materias-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&carpeta);
        let mut base = Base::abrir(carpeta.join("datos.db"), [7; 32], std::sync::Arc::new(ahora)).unwrap();
        base.escribir(|tx| {
            tx.execute_batch(
                "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el)
                 VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1, 0, 2, '2026-10-14T10:00:00.000Z'),
                        ('9001', 'Tutorías-DIIT', 'TUTO_DEP', '01', 'Alumno/a', 1, 1, 3, 4, '2026-10-14T10:00:00.000Z');",
            )
        })
        .unwrap();
        (base, carpeta)
    }

    /// Si se sigue, y lo que se leyó la última vez.
    fn contadores(base: &Base, id: &str) -> (bool, Option<i64>, Option<i64>, Option<String>) {
        base.conexion()
            .query_row("SELECT seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el FROM comisiones WHERE id = ?", [id], |f| {
                Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?))
            })
            .unwrap()
    }

    #[test]
    fn dejar_de_seguirla_conserva_lo_leido_y_volver_a_seguirla_empieza_de_cero() {
        let (mut base, carpeta) = base_propia("seguir");
        let leida = Some("2026-10-14T10:00:00.000Z".to_string());

        // Seguir una que ya se sigue no cambia nada.
        seguir(&mut base, "1001", true).unwrap();
        assert_eq!(contadores(&base, "1001"), (true, Some(0), Some(2), leida.clone()));

        seguir(&mut base, "1001", false).unwrap();
        assert_eq!(contadores(&base, "1001"), (false, Some(0), Some(2), leida.clone()));

        seguir(&mut base, "1001", true).unwrap();
        assert_eq!(contadores(&base, "1001"), (true, None, None, None));
        // La otra materia queda igual, y lo cambiado está en disco.
        assert_eq!(contadores(&base, "9001"), (true, Some(3), Some(4), leida));
        let reabierta = Base::abrir(carpeta.join("datos.db"), [7; 32], std::sync::Arc::new(ahora)).unwrap();
        assert_eq!(contadores(&reabierta, "1001"), (true, None, None, None));
        std::fs::remove_dir_all(carpeta).unwrap();
    }

    #[test]
    fn solo_acepta_rutas_dentro_de_miel() {
        assert!(es_ruta_de_miel("/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002"));
        assert!(es_ruta_de_miel("/portafolio/entregas/comision/1001/id/613"));

        assert!(!es_ruta_de_miel("https://otro.sitio/"));
        assert!(!es_ruta_de_miel("//otro.sitio/x"));
        assert!(!es_ruta_de_miel("/a/../../etc"));
        assert!(!es_ruta_de_miel("/buscar?q=1"));
        assert!(!es_ruta_de_miel("/@otro.sitio"));
        assert!(!es_ruta_de_miel("/a
"));
        assert!(!es_ruta_de_miel("mensajeria"));
        assert!(!es_ruta_de_miel(""));
        assert!(!es_ruta_de_miel(&format!("/{}", "a".repeat(300))));
    }
}
