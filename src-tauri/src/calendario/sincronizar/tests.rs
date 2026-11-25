//! Los casos de `tests/calendar-sync.test.ts`.

use std::collections::{BTreeMap, HashSet};
use std::fs;

use chrono::DateTime;

use super::*;
use crate::base::Reloj;
use crate::cifrado::clave_nueva;

const ZONA: &str = "America/Argentina/Buenos_Aires";

/// Google Calendar de mentira: guarda calendarios y eventos en memoria y anota cada pedido. Como Google, un evento
/// borrado conserva su id: crearlo de nuevo da 409, y actualizarlo lo devuelve.
#[derive(Default)]
struct GoogleFalso {
    calendarios: Mutex<BTreeMap<String, Vec<(String, EventoDeCalendario)>>>,
    cancelados: Mutex<HashSet<String>>,
    pedidos: Mutex<Vec<String>>,
    proximo: Mutex<u32>,
    /// Lo que falla al crear un evento: por título, con qué estado.
    falla_al_crear: Mutex<Vec<(String, u16)>>,
}

fn error(estado: u16) -> ErrorDeGoogle {
    ErrorDeGoogle::Respuesta { estado, mensaje: format!("Google Calendar respondió {estado}") }
}

impl GoogleFalso {
    fn anotar(&self, pedido: String) {
        self.pedidos.lock().unwrap().push(pedido);
    }

    fn titulos(&self) -> Vec<String> {
        self.calendarios.lock().unwrap().values().flatten().map(|(_, e)| e.summary.clone()).collect()
    }

    fn pedidos(&self) -> Vec<String> {
        self.pedidos.lock().unwrap().clone()
    }
}

impl ApiDeCalendar for &'static GoogleFalso {
    async fn crear_calendario(&self, nombre: &str, _: &str) -> Result<String, ErrorDeGoogle> {
        let mut proximo = self.proximo.lock().unwrap();
        *proximo += 1;
        let id = format!("cal{proximo}");
        self.calendarios.lock().unwrap().insert(id.clone(), vec![]);
        self.anotar(format!("crear calendario {nombre}"));
        Ok(id)
    }

    async fn crear_evento(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario) -> Result<(), ErrorDeGoogle> {
        let falla = self.falla_al_crear.lock().unwrap().iter().find(|(titulo, _)| *titulo == evento.summary).map(|(_, estado)| *estado);
        if let Some(estado) = falla {
            return Err(error(estado));
        }
        let mut calendarios = self.calendarios.lock().unwrap();
        let eventos = calendarios.get_mut(calendario).ok_or_else(|| error(404))?;
        if eventos.iter().any(|(id, _)| id == evento_id) || self.cancelados.lock().unwrap().contains(evento_id) {
            return Err(error(409));
        }
        eventos.push((evento_id.into(), evento.clone()));
        self.anotar(format!("crear {}", evento.summary));
        Ok(())
    }

    async fn cambiar_evento(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario) -> Result<(), ErrorDeGoogle> {
        let mut calendarios = self.calendarios.lock().unwrap();
        let eventos = calendarios.get_mut(calendario).ok_or_else(|| error(404))?;
        match eventos.iter_mut().find(|(id, _)| id == evento_id) {
            Some((_, anterior)) => *anterior = evento.clone(),
            None if self.cancelados.lock().unwrap().remove(evento_id) => eventos.push((evento_id.into(), evento.clone())),
            None => return Err(error(404)),
        }
        self.anotar(format!("cambiar {}", evento.summary));
        Ok(())
    }

    async fn borrar_evento(&self, calendario: &str, evento_id: &str) -> Result<(), ErrorDeGoogle> {
        let mut calendarios = self.calendarios.lock().unwrap();
        let eventos = calendarios.get_mut(calendario).ok_or_else(|| error(404))?;
        let antes = eventos.len();
        eventos.retain(|(id, _)| id != evento_id);
        if eventos.len() == antes {
            return Err(error(410));
        }
        self.cancelados.lock().unwrap().insert(evento_id.into());
        self.anotar(format!("borrar {evento_id}"));
        Ok(())
    }

    async fn borrar_calendario(&self, calendario: &str) -> Result<(), ErrorDeGoogle> {
        self.calendarios.lock().unwrap().remove(calendario).ok_or_else(|| error(404))?;
        self.anotar("borrar calendario".into());
        Ok(())
    }
}

/// El id del calendario, que en la app va junto al permiso de Google.
#[derive(Clone, Default)]
struct IdEnMemoria(Arc<Mutex<Option<String>>>);

impl IdDelCalendario for IdEnMemoria {
    fn leer(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn guardar(&self, id: Option<String>) -> Result<(), ErrorDeGoogle> {
        *self.0.lock().unwrap() = id;
        Ok(())
    }
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    google: &'static GoogleFalso,
    id: IdEnMemoria,
    carga: CargaDelCalendario<&'static GoogleFalso>,
}

fn prueba(nombre: &str) -> Prueba {
    let carpeta = std::env::temp_dir().join(format!("colmena-calendario-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let reloj: Reloj = Arc::new(|| DateTime::parse_from_rfc3339("2026-10-21T12:00:00.000Z").unwrap());
    let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), reloj).unwrap()));
    let google: &'static GoogleFalso = Box::leak(Box::default());
    let id = IdEnMemoria::default();
    let carga = CargaDelCalendario::new(base.clone(), google, Box::new(id.clone()), ZONA.into());
    let p = Prueba { base, google, id, carga };
    p.sql(
        "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el)
         VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1, 0, 0, NULL)",
    );
    p
}

impl Prueba {
    fn sql(&self, consulta: &str) {
        self.base.lock().unwrap().escribir(|tx| tx.execute_batch(consulta)).unwrap();
    }

    fn recordatorio(&self, id: i64, estado: &str, titulo: &str, vence: &str) {
        self.base
            .lock()
            .unwrap()
            .escribir(|tx| {
                tx.execute(
                    "INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, formato, creado_el, cambio_el)
                     VALUES (?, 'miel', ?, ?, ?, '1001', 'PDF', '2026-10-01T10:00', '2026-10-01T10:00')",
                    params![id, estado, titulo, vence],
                )
            })
            .unwrap();
    }

    fn anotados(&self) -> Vec<i64> {
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare("SELECT recordatorio_id FROM calendario_eventos ORDER BY recordatorio_id").unwrap();
        consulta.query_map([], |f| f.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
}

#[test]
fn el_evento_termina_a_la_hora_de_la_entrega_y_avisa_a_3_dias_1_dia_y_3_horas() {
    let entrega = EntregaEnCalendario { titulo: "TP 1".into(), vence: "2026-10-24T00:10".into(), materia: Some("Álgebra".into()), formato: Some("PDF".into()) };
    let evento = evento_de(&entrega, ZONA);

    assert_eq!(evento.start, Momento { date_time: "2026-10-23T23:40:00".into(), time_zone: ZONA.into() });
    assert_eq!(evento.end, Momento { date_time: "2026-10-24T00:10:00".into(), time_zone: ZONA.into() });
    // Empieza 30 minutos antes: cada alarma se corre lo mismo para caer a esa distancia de la entrega.
    assert_eq!(evento.reminders.overrides.iter().map(|a| a.minutes).collect::<Vec<_>>(), [3 * 24 * 60 + 30, 24 * 60 + 30, 3 * 60 + 30]);
    assert_eq!(evento.description, "Álgebra\nFormato: PDF\nLo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.");
    let sin_nada = EntregaEnCalendario { materia: None, formato: Some(String::new()), ..entrega };
    assert_eq!(evento_de(&sin_nada, ZONA).description, "Lo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.");
}

#[tokio::test]
async fn crea_el_calendario_colmena_una_vez_y_un_evento_por_cada_confirmado_o_vencido() {
    let p = prueba("crea");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.recordatorio(2, "vencido", "TP 0", "2026-10-01T23:59");
    p.recordatorio(3, "por_verificar", "Parcial", "2026-10-30T19:00");
    p.recordatorio(4, "entregado", "TP viejo", "2026-09-20T23:59");

    p.carga.correr().await.unwrap();
    p.carga.correr().await.unwrap();

    assert_eq!(p.google.pedidos(), ["crear calendario Colmena", "crear TP 1", "crear TP 0"]);
    assert_eq!(p.carga.cantidad(), 2);
}

#[tokio::test]
async fn las_notas_del_recordatorio_no_salen_de_la_pc() {
    let p = prueba("notas");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.sql("UPDATE recordatorios SET notas = 'pedirle el resumen a Ana' WHERE id = 1");

    p.carga.correr().await.unwrap();

    let enviado = serde_json::to_string(&p.google.calendarios.lock().unwrap()["cal1"][0].1).unwrap();
    assert!(!enviado.contains("Ana"), "{enviado}");
}

#[tokio::test]
async fn si_cambia_la_fecha_cambia_el_evento_y_lo_igual_no_se_vuelve_a_mandar() {
    let p = prueba("cambia");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();
    p.sql("UPDATE recordatorios SET vence = '2026-10-27T23:59' WHERE id = 1");

    p.carga.correr().await.unwrap();

    assert_eq!(p.google.pedidos()[2..], ["cambiar TP 1"]);
    assert_eq!(p.google.calendarios.lock().unwrap()["cal1"][0].1.end.date_time, "2026-10-27T23:59:00");
}

#[tokio::test]
async fn lo_entregado_descartado_o_borrado_sale_del_calendario() {
    let p = prueba("sale");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.recordatorio(2, "confirmado", "TP 2", "2026-10-25T23:59");
    p.recordatorio(3, "confirmado", "TP 3", "2026-10-26T23:59");
    p.carga.correr().await.unwrap();

    p.sql(
        "UPDATE recordatorios SET estado = 'entregado' WHERE id = 1;
         UPDATE recordatorios SET estado = 'descartado' WHERE id = 2;
         DELETE FROM recordatorios WHERE id = 3;",
    );
    p.carga.correr().await.unwrap();

    assert!(p.google.titulos().is_empty());
    assert!(p.anotados().is_empty());
}

#[tokio::test]
async fn un_evento_que_alguien_borro_en_google_se_crea_de_nuevo_cuando_hace_falta_cambiarlo() {
    let p = prueba("borrado");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();
    p.google.calendarios.lock().unwrap().get_mut("cal1").unwrap().clear();
    p.sql("UPDATE recordatorios SET titulo = 'TP 1 (corregido)' WHERE id = 1");

    p.carga.correr().await.unwrap();

    assert_eq!(p.google.titulos(), ["TP 1 (corregido)"]);
}

#[tokio::test]
async fn si_alguien_borro_el_calendario_colmena_lo_arma_de_nuevo_con_todos_los_eventos() {
    let p = prueba("sin-calendario");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();
    p.google.calendarios.lock().unwrap().clear();
    p.recordatorio(2, "confirmado", "TP 2", "2026-10-25T23:59");

    p.carga.correr().await.unwrap();

    assert_eq!(p.google.calendarios.lock().unwrap().len(), 1);
    let mut titulos = p.google.titulos();
    titulos.sort();
    assert_eq!(titulos, ["TP 1", "TP 2"]);
    assert_eq!(p.id.leer().as_deref(), Some("cal2"));
}

#[tokio::test]
async fn un_error_de_google_que_no_es_no_esta_corta_la_carga_sin_perder_lo_ya_hecho() {
    let p = prueba("corta");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.recordatorio(2, "confirmado", "TP 2", "2026-10-25T23:59");
    p.google.falla_al_crear.lock().unwrap().push(("TP 2".into(), 401));

    let err = p.carga.correr().await.unwrap_err();

    assert!(err.es_permiso_vencido(), "{err:?}");
    assert_eq!(p.anotados(), [1]);
}

#[tokio::test]
async fn un_evento_que_google_rechaza_no_frena_a_los_demas_se_avisa_y_se_reintenta_en_la_carga_siguiente() {
    let p = prueba("rechaza");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.recordatorio(2, "confirmado", "TP 2", "2026-10-25T23:59");
    p.recordatorio(3, "confirmado", "TP 3", "2026-10-26T23:59");
    p.google.falla_al_crear.lock().unwrap().push(("TP 2".into(), 400));

    let err = p.carga.correr().await.unwrap_err();
    assert!(err.mensaje().starts_with("Google Calendar no aceptó un evento: TP 2"), "{}", err.mensaje());
    assert_eq!(p.google.titulos(), ["TP 1", "TP 3"]);

    p.google.falla_al_crear.lock().unwrap().clear();
    p.carga.correr().await.unwrap();
    assert_eq!(p.google.titulos(), ["TP 1", "TP 3", "TP 2"]);
}

#[tokio::test]
async fn si_la_app_se_cerro_antes_de_anotar_el_evento_la_carga_siguiente_no_lo_duplica() {
    let p = prueba("duplica");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();
    p.sql("DELETE FROM calendario_eventos");

    p.carga.correr().await.unwrap();

    assert_eq!(p.google.titulos(), ["TP 1"]);
    assert_eq!(p.google.pedidos()[2..], ["cambiar TP 1"]);
}

#[tokio::test]
async fn lo_que_se_saco_del_calendario_y_vuelve_a_hacer_falta_reaparece_con_el_mismo_evento() {
    let p = prueba("reaparece");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();
    p.sql("UPDATE recordatorios SET estado = 'descartado' WHERE id = 1");
    p.carga.correr().await.unwrap();
    p.sql("UPDATE recordatorios SET estado = 'confirmado' WHERE id = 1");

    p.carga.correr().await.unwrap();

    assert_eq!(p.google.titulos(), ["TP 1"]);
}

#[tokio::test]
async fn al_desconectar_borra_el_calendario_entero_de_google_y_cuenta_cero_entregas() {
    let p = prueba("desconectar");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();
    assert_eq!(p.carga.cantidad(), 1);

    p.carga.borrar().await.unwrap();
    // Si ya lo habían borrado en Google, igual queda desconectado.
    p.carga.borrar().await.unwrap();

    assert!(p.google.calendarios.lock().unwrap().is_empty());
    assert_eq!(p.id.leer(), None);
    assert_eq!(p.carga.cantidad(), 0);
}

#[tokio::test]
async fn al_desconectar_la_cuenta_se_olvida_el_calendario_y_sus_eventos() {
    let p = prueba("olvidar");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");
    p.carga.correr().await.unwrap();

    p.carga.olvidar().unwrap();
    p.carga.correr().await.unwrap();

    assert_eq!(p.google.pedidos().iter().filter(|p| p.starts_with("crear calendario")).count(), 2);
}

#[tokio::test]
async fn la_firma_es_la_misma_que_anota_electron() {
    let p = prueba("firma");
    p.recordatorio(1, "confirmado", "TP 1", "2026-10-24T23:59");

    p.carga.correr().await.unwrap();

    let firma: String = p.base.lock().unwrap().conexion().query_row("SELECT firma FROM calendario_eventos", [], |f| f.get(0)).unwrap();
    assert_eq!(
        firma,
        r#"{"summary":"TP 1","description":"Álgebra\nFormato: PDF\nLo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.","start":{"dateTime":"2026-10-24T23:29:00","timeZone":"America/Argentina/Buenos_Aires"},"end":{"dateTime":"2026-10-24T23:59:00","timeZone":"America/Argentina/Buenos_Aires"},"reminders":{"useDefault":false,"overrides":[{"method":"popup","minutes":4350},{"method":"popup","minutes":1470},{"method":"popup","minutes":210}]},"status":"confirmed"}"#
    );
}
