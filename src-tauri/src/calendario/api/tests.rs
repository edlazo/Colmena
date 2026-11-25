//! Los pedidos a Google Calendar: cada uno con un permiso vigente, a su ruta y con los errores como `GoogleError`.

use std::sync::Mutex;

use chrono::{Local, TimeZone};
use serde_json::json;

use super::*;
use crate::calendario::google::tests::{CuentaEnMemoria, HttpFalso};
use crate::calendario::google::{ClienteDeGoogle, CuentaDeGoogle, DireccionesDeGoogle};

fn evento() -> EventoDeCalendario {
    let momento = |hora: &str| Momento { date_time: format!("2026-10-30T{hora}:00"), time_zone: "America/Argentina/Buenos_Aires".into() };
    EventoDeCalendario {
        summary: "TP 2".into(),
        description: "Álgebra\nLo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.".into(),
        start: momento("23:29"),
        end: momento("23:59"),
        reminders: Alarmas { use_default: false, overrides: vec![Alarma { method: "popup", minutes: 4350 }] },
        status: "confirmed",
    }
}

/// Un calendario de Google con una cuenta conectada; el primer pedido de Google es el permiso corto.
fn calendario(respuestas: impl IntoIterator<Item = (u16, Value)>) -> (CalendarioDeGoogle<HttpFalso>, Arc<HttpFalso>) {
    let http = HttpFalso::con(std::iter::once((200, json!({ "access_token": "corto", "expires_in": 3600 }))).chain(respuestas));
    let cuenta = CuentaDeGoogle { refresh: Some("largo".into()), email: None, calendar_id: None, synced_at: None, leftover: None };
    let almacen = Arc::new(CuentaEnMemoria(Mutex::new(Some(cuenta))));
    let cliente = ClienteDeGoogle { id: "cliente".into(), secreto: "secreto".into() };
    let reloj = Arc::new(|| Local.timestamp_millis_opt(0).unwrap());
    let permiso = PermisoDeGoogle::new(DireccionesDeGoogle::falso("http://127.0.0.1:4011"), cliente, Box::new(almacen), http.clone(), reloj);
    (CalendarioDeGoogle::new(http.clone(), Arc::new(permiso)), http)
}

fn pedido(http: &HttpFalso, i: usize) -> (Metodo, String, Option<Value>) {
    let p = http.pedidos.lock().unwrap()[i].clone();
    assert!(p.cabeceras.contains(&("Authorization", "Bearer corto".into())), "{p:?}");
    (p.metodo, p.url, p.cuerpo.map(|c| serde_json::from_str(&c).unwrap()))
}

#[tokio::test]
async fn cada_pedido_lleva_el_permiso_vigente_y_va_a_su_ruta_con_el_id_codificado() {
    let cal = "abc@group.calendar.google.com";
    let (calendario, http) = calendario([(200, json!({ "id": cal })), (200, json!({})), (200, json!({})), (204, json!(null)), (204, json!(null))]);

    assert_eq!(calendario.crear_calendario("Colmena", "America/Argentina/Buenos_Aires").await.unwrap(), cal);
    calendario.crear_evento(cal, "colmena7", &evento()).await.unwrap();
    calendario.cambiar_evento(cal, "colmena7", &evento()).await.unwrap();
    calendario.borrar_evento(cal, "colmena7").await.unwrap();
    calendario.borrar_calendario(cal).await.unwrap();

    let base = "http://127.0.0.1:4011/calendar/v3/calendars";
    let codificado = "abc%40group.calendar.google.com";
    assert_eq!(pedido(&http, 1), (Metodo::Post, base.to_string(), Some(json!({ "summary": "Colmena", "timeZone": "America/Argentina/Buenos_Aires" }))));
    let (metodo, url, cuerpo) = pedido(&http, 2);
    assert_eq!((metodo, url.as_str()), (Metodo::Post, format!("{base}/{codificado}/events").as_str()));
    let mut con_id = serde_json::to_value(evento()).unwrap();
    con_id["id"] = json!("colmena7");
    assert_eq!(cuerpo, Some(con_id));
    assert_eq!(pedido(&http, 3), (Metodo::Put, format!("{base}/{codificado}/events/colmena7"), Some(serde_json::to_value(evento()).unwrap())));
    assert_eq!(pedido(&http, 4), (Metodo::Delete, format!("{base}/{codificado}/events/colmena7"), None));
    assert_eq!(pedido(&http, 5), (Metodo::Delete, format!("{base}/{codificado}"), None));
    // El permiso corto se pidió una sola vez.
    assert_eq!(http.pedidos.lock().unwrap().len(), 6);
}

#[tokio::test]
async fn una_respuesta_de_error_dice_su_estado_y_un_401_es_el_permiso_vencido() {
    let (calendario, _) = calendario([(404, json!({ "error": {} })), (401, json!({}))]);

    let no_esta = calendario.borrar_evento("cal1", "colmena7").await.unwrap_err();
    assert_eq!(no_esta, ErrorDeGoogle::Respuesta { estado: 404, mensaje: "Google Calendar respondió 404 a DELETE /calendars/cal1/events/colmena7".into() });
    assert!(!no_esta.es_permiso_vencido());
    assert!(calendario.crear_calendario("Colmena", "UTC").await.unwrap_err().es_permiso_vencido());
}

#[test]
fn el_evento_va_como_lo_arma_electron_en_el_mismo_orden() {
    let texto = serde_json::to_string(&evento()).unwrap();

    assert_eq!(
        texto,
        r#"{"summary":"TP 2","description":"Álgebra\nLo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.","start":{"dateTime":"2026-10-30T23:29:00","timeZone":"America/Argentina/Buenos_Aires"},"end":{"dateTime":"2026-10-30T23:59:00","timeZone":"America/Argentina/Buenos_Aires"},"reminders":{"useDefault":false,"overrides":[{"method":"popup","minutes":4350}]},"status":"confirmed"}"#
    );
}
