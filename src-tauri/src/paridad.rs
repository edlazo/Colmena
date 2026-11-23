//! La comparación de las consultas del espejo con las de la app de Electron: las dos leen la base
//! inventada de `fixtures/espejo/datos.sql` y `tests/consultas-espejo.test.ts` guarda en
//! `fixtures/espejo/consultas/` lo que devuelve Electron por IPC. Si Electron cambia una consulta,
//! ese test se actualiza con `npx vitest run -u` y estos tests muestran qué hay que cambiar acá.

use chrono::{DateTime, FixedOffset, TimeZone};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};

use crate::{espejo, materias, panel, recordatorios};

macro_rules! devuelto_por_electron {
    ($nombre:literal) => {
        serde_json::from_str::<Value>(include_str!(concat!("../../fixtures/espejo/consultas/", $nombre, ".json"))).unwrap()
    };
}

/// El mismo momento que en el test de TypeScript (15:00 UTC), en Buenos Aires.
fn ahora() -> DateTime<FixedOffset> {
    FixedOffset::west_opt(3 * 3600).unwrap().with_ymd_and_hms(2026, 10, 14, 12, 0, 0).unwrap()
}

fn base() -> Connection {
    let base = Connection::open_in_memory().unwrap();
    base.execute_batch(include_str!("../../fixtures/espejo/esquema.sql")).unwrap();
    base.execute_batch(include_str!("../../fixtures/espejo/datos.sql")).unwrap();
    base
}

fn valor<T: Serialize>(dato: T) -> Value {
    serde_json::to_value(dato).unwrap()
}

#[test]
fn el_panel_es_igual_al_de_electron() {
    let base = base();
    // Como `panel_get`.
    let cerrada_el = espejo::ajuste(&base, "app_cerrada_el").unwrap();
    let leido = json!({ "panel": panel::leer(&base, ahora(), cerrada_el.as_deref()).unwrap() });
    assert_eq!(leido, devuelto_por_electron!("panel"));
}

#[test]
fn las_materias_son_iguales_a_las_de_electron() {
    let base = base();
    let detalle = |id| valor(materias::detalle(&base, ahora(), id).unwrap());
    let leido = json!({
        "lista": materias::lista(&base, ahora()).unwrap(),
        "1001": detalle("1001"),
        "1002": detalle("1002"),
        "9999": detalle("9999"),
    });
    assert_eq!(leido, devuelto_por_electron!("materias"));
}

#[test]
fn los_recordatorios_son_iguales_a_los_de_electron() {
    let leido = json!({ "recordatorios": recordatorios::recordatorios(&base()).unwrap() });
    assert_eq!(leido, devuelto_por_electron!("recordatorios"));
}

#[test]
fn las_notificaciones_son_iguales_a_las_de_electron() {
    let base = base();
    let leido = json!({
        "lista": recordatorios::notificaciones(&base).unwrap(),
        "sinLeer": recordatorios::sin_leer(&base).unwrap(),
    });
    assert_eq!(leido, devuelto_por_electron!("notificaciones"));
}
