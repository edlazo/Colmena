//! La pantalla de recordatorios y el historial de notificaciones, leídos de la base del espejo.
//! Son `list` de `src/core/reminders/reminders-service.ts` y `list`/`unreadCount` de
//! `src/core/notifications/store.ts`, con el mismo resultado. Lo que cambia algo (confirmar,
//! editar, marcar como leídas) no va en el espejo.
//!
//! En modo pruebas, `cambios` crea y cambia los recordatorios, `datos` revisa lo que llega del editor y
//! `plazos` encuentra las fechas en los textos.

mod cambios;
mod datos;
mod plazos;

pub use cambios::Recordatorios;
pub use datos::{datos_validos, id_valido};

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::panel::{Fuente, fuente};

type Resultado<T> = rusqlite::Result<T>;

/// Cuántas notificaciones muestra el historial, como en la app de Electron.
const MAX_NOTIFICACIONES: i64 = 100;

#[derive(Debug, PartialEq, Serialize)]
pub struct Propuesta {
    vence: String,
    frase: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recordatorio {
    id: i64,
    titulo: String,
    materia: Option<String>,
    vence: String,
    estado: String,
    origen: String,
    formato: Option<String>,
    notas: Option<String>,
    comision_id: Option<String>,
    practica: Option<String>,
    practica_id: Option<String>,
    grupal: bool,
    entregada_el: Option<String>,
    propuesta: Option<Propuesta>,
    fuente: Option<Fuente>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notificacion {
    id: i64,
    tipo: String,
    titulo: String,
    cuerpo: String,
    enlace: Option<String>,
    creada_el: String,
    leida: bool,
}

/// Todos, por estado (primero lo que pide atención) y, dentro de cada uno, por fecha.
pub fn recordatorios(base: &Connection) -> Resultado<Vec<Recordatorio>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, r.comision_id, c.nombre, r.vence, r.estado, r.origen, r.formato, r.notas,
                r.propuesta_vence, r.propuesta_frase, p.nombre, p.id, p.entrega,
                (p.nombre LIKE '%grupal%' OR EXISTS (SELECT 1 FROM practica_historial h
                   WHERE h.comision_id = p.comision_id AND h.practica_id = p.id AND h.grupo IS NOT NULL))
         FROM recordatorios r
         LEFT JOIN comisiones c ON c.id = r.comision_id
         LEFT JOIN practicas p ON p.comision_id = r.comision_id AND p.id = r.practica_id
         ORDER BY CASE r.estado WHEN 'por_verificar' THEN 0 WHEN 'confirmado' THEN 1 WHEN 'vencido' THEN 2 WHEN 'entregado' THEN 3 ELSE 4 END,
                  r.vence, r.id",
    )?;
    let filas = consulta
        .query_map([], |f| {
            let propuesta: Option<String> = f.get(9)?;
            let frase: Option<String> = f.get(10)?;
            Ok(Recordatorio {
                id: f.get(0)?,
                titulo: f.get(1)?,
                comision_id: f.get(2)?,
                materia: f.get(3)?,
                vence: f.get(4)?,
                estado: f.get(5)?,
                origen: f.get(6)?,
                formato: f.get(7)?,
                notas: f.get(8)?,
                propuesta: propuesta.filter(|vence| !vence.is_empty()).map(|vence| Propuesta { vence, frase }),
                practica: f.get(11)?,
                practica_id: f.get(12)?,
                entregada_el: f.get(13)?,
                // Sin práctica enlazada la cuenta da NULL: no se sabe si es grupal.
                grupal: f.get::<_, Option<i64>>(14)? == Some(1),
                fuente: None,
            })
        })?
        .collect::<Resultado<Vec<_>>>()?;
    filas
        .into_iter()
        .map(|mut r| {
            r.fuente = fuente(base, r.id)?;
            Ok(r)
        })
        .collect()
}

/// El historial, lo más reciente primero.
pub fn notificaciones(base: &Connection) -> Resultado<Vec<Notificacion>> {
    let mut consulta = base.prepare(
        "SELECT id, tipo, titulo, cuerpo, enlace, creada_el, leida_el FROM notificaciones
         ORDER BY creada_el DESC, id DESC LIMIT ?",
    )?;
    consulta
        .query_map(params![MAX_NOTIFICACIONES], |f| {
            Ok(Notificacion {
                id: f.get(0)?,
                tipo: f.get(1)?,
                titulo: f.get(2)?,
                cuerpo: f.get(3)?,
                enlace: f.get(4)?,
                creada_el: f.get(5)?,
                leida: f.get::<_, Option<String>>(6)?.is_some(),
            })
        })?
        .collect()
}

pub fn sin_leer(base: &Connection) -> Resultado<i64> {
    base.query_row("SELECT COUNT(*) FROM notificaciones WHERE leida_el IS NULL", [], |f| f.get(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base() -> Connection {
        let base = Connection::open_in_memory().unwrap();
        base.execute_batch(include_str!("../../fixtures/espejo/esquema.sql")).unwrap();
        base.execute(
            "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida)
             VALUES ('1001', 'Calidad de Software', '3621', '01-1300', 'Alumno/a', 0, 1)",
            [],
        )
        .unwrap();
        base
    }

    fn recordatorio(base: &Connection, id: i64, estado: &str, titulo: &str, vence: &str, practica: Option<&str>) {
        base.execute(
            "INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, creado_el, cambio_el)
             VALUES (?, 'miel', ?, ?, ?, '1001', ?, '2026-10-01T10:00', '2026-10-01T10:00')",
            params![id, estado, titulo, vence, practica],
        )
        .unwrap();
    }

    fn notificacion(base: &Connection, clave: &str, creada_el: &str, leida_el: Option<&str>) {
        base.execute(
            "INSERT INTO notificaciones (clave, tipo, titulo, cuerpo, enlace, creada_el, leida_el)
             VALUES (?, 'docente', ?, 'De Docente, Ana', NULL, ?, ?)",
            params![clave, format!("Aviso {clave}"), creada_el, leida_el],
        )
        .unwrap();
    }

    #[test]
    fn primero_lo_que_pide_atencion_y_dentro_de_cada_estado_por_fecha() {
        let base = base();
        recordatorio(&base, 1, "descartado", "Lectura", "2026-10-05T23:59", None);
        recordatorio(&base, 2, "confirmado", "TP 2", "2026-10-20T23:59", None);
        recordatorio(&base, 3, "por_verificar", "TP 3", "2026-10-23T20:00", None);
        recordatorio(&base, 4, "confirmado", "TP 1", "2026-10-16T20:00", None);
        recordatorio(&base, 5, "vencido", "Cuestionario", "2026-10-01T18:00", None);
        recordatorio(&base, 6, "entregado", "TP 0", "2026-09-30T23:59", None);

        let titulos: Vec<_> = recordatorios(&base).unwrap().into_iter().map(|r| r.titulo).collect();
        assert_eq!(titulos, ["TP 3", "TP 1", "TP 2", "Cuestionario", "TP 0", "Lectura"]);
    }

    #[test]
    fn trae_la_materia_la_practica_enlazada_si_es_grupal_y_la_fuente() {
        let base = base();
        base.execute_batch(
            "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, entrega, previo, visto_el, cambio_el)
             VALUES ('1001', '90001', 'Actividad Práctica: CAJA BLANCA', 'Unidad 3', 'Obligatoria', '2026-10-12T18:05:00', 0, '2026-10-01', '2026-10-01');
             INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, grupo, visto_el)
             VALUES ('1001', '90001', 'entrega', '2026-10-12T18:05:00', 1, 'Grupo 05', '2026-10-12');",
        )
        .unwrap();
        recordatorio(&base, 1, "confirmado", "CAJA BLANCA", "2026-10-16T20:00", Some("90001"));
        recordatorio(&base, 2, "confirmado", "TP grupal", "2026-10-20T20:00", None);
        base.execute(
            "INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace) VALUES (1, 'practica', '90001', 'Vence el 16/10', '/x')",
            [],
        )
        .unwrap();

        let lista = serde_json::to_value(recordatorios(&base).unwrap()).unwrap();
        assert_eq!(
            lista[0],
            json!({
                "id": 1, "titulo": "CAJA BLANCA", "materia": "Calidad de Software", "vence": "2026-10-16T20:00",
                "estado": "confirmado", "origen": "miel", "formato": null, "notas": null, "comisionId": "1001",
                "practica": "Actividad Práctica: CAJA BLANCA", "practicaId": "90001", "grupal": true,
                "entregadaEl": "2026-10-12T18:05:00", "propuesta": null,
                "fuente": { "tipo": "practica", "frase": "Vence el 16/10", "enlace": "/x", "autor": null, "fecha": null }
            })
        );
        // Sin práctica enlazada no se sabe: no se ofrece "Lo entregó otro compañero" por el título.
        assert_eq!((&lista[1]["practica"], &lista[1]["grupal"], &lista[1]["fuente"]), (&json!(null), &json!(false), &json!(null)));
    }

    #[test]
    fn una_prorroga_trae_la_fecha_nueva_y_su_frase() {
        let base = base();
        recordatorio(&base, 1, "confirmado", "TP 1", "2026-10-16T20:00", None);
        base.execute(
            "UPDATE recordatorios SET propuesta_vence = '2026-10-21T20:00', propuesta_frase = 'Se extiende hasta el 21/10.'",
            [],
        )
        .unwrap();
        assert_eq!(
            recordatorios(&base).unwrap()[0].propuesta,
            Some(Propuesta { vence: "2026-10-21T20:00".into(), frase: Some("Se extiende hasta el 21/10.".into()) })
        );
    }

    #[test]
    fn las_notificaciones_van_de_la_mas_reciente_a_la_mas_vieja_con_si_se_leyeron() {
        let base = base();
        notificacion(&base, "a", "2026-10-14T12:00:00.000Z", Some("2026-10-14T13:00:00.000Z"));
        notificacion(&base, "b", "2026-10-14T15:00:00.000Z", None);
        notificacion(&base, "c", "2026-10-14T15:00:00.000Z", None);

        let lista = serde_json::to_value(notificaciones(&base).unwrap()).unwrap();
        assert_eq!(
            lista[0],
            json!({ "id": 3, "tipo": "docente", "titulo": "Aviso c", "cuerpo": "De Docente, Ana", "enlace": null,
                    "creadaEl": "2026-10-14T15:00:00.000Z", "leida": false })
        );
        let resumen: Vec<_> = lista.as_array().unwrap().iter().map(|n| (n["id"].clone(), n["leida"].clone())).collect();
        assert_eq!(resumen, [(json!(3), json!(false)), (json!(2), json!(false)), (json!(1), json!(true))]);
        assert_eq!(sin_leer(&base).unwrap(), 2);
    }

    #[test]
    fn el_historial_muestra_hasta_100() {
        let base = base();
        for i in 0..105 {
            notificacion(&base, &i.to_string(), &format!("2026-10-14T12:00:{:02}.000Z", i % 60), None);
        }
        assert_eq!(notificaciones(&base).unwrap().len(), 100);
        assert_eq!(sin_leer(&base).unwrap(), 105);
    }
}
