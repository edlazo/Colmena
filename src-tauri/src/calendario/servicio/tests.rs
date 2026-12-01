//! Los casos de "la conexión desde Cuenta" de `tests/calendar-connect.test.ts`.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use chrono::{DateTime, Local};
use serde_json::json;
use tokio::sync::Notify;

use super::*;

const EMAIL: &str = "lucia.fernandez@ejemplo.com";

fn conectada() -> CuentaDeGoogle {
    CuentaDeGoogle {
        refresh: Some("largo".into()),
        email: Some(EMAIL.into()),
        calendar_id: Some("cal1".into()),
        synced_at: Some("2026-10-21T18:02:00.000Z".into()),
        leftover: None,
    }
}

/// Qué hace el navegador al conectar.
#[derive(Clone, Copy, PartialEq)]
enum AlIngresar {
    Autoriza,
    EsperaHastaCancelar,
}

/// La cuenta de Google de mentira, como la guarda `PermisoDeGoogle`.
struct CuentaFalsa {
    cuenta: Mutex<Option<CuentaDeGoogle>>,
    al_ingresar: AlIngresar,
}

impl CuentaDeGoogleConectable for Arc<CuentaFalsa> {
    fn cuenta(&self) -> Option<CuentaDeGoogle> {
        self.cuenta.lock().unwrap().clone()
    }

    fn anotar_la_carga(&self, synced_at: &str) -> Result<(), ErrorDeGoogle> {
        if let Some(cuenta) = self.cuenta.lock().unwrap().as_mut() {
            cuenta.synced_at = Some(synced_at.into());
        }
        Ok(())
    }

    async fn desconectar(&self, sobrante: Option<Sobrante>, calendar_id: Option<String>) -> Result<(), ErrorDeGoogle> {
        let mut cuenta = self.cuenta.lock().unwrap();
        *cuenta = match (sobrante, cuenta.take()) {
            (Some(sobrante), Some(c)) => Some(CuentaDeGoogle { refresh: None, email: c.email, calendar_id, synced_at: None, leftover: Some(sobrante) }),
            _ => None,
        };
        Ok(())
    }

    async fn ingresar(&self, cancelar: CancellationToken) -> Result<(), String> {
        if self.al_ingresar == AlIngresar::EsperaHastaCancelar {
            cancelar.cancelled().await;
            return Err("Se canceló la conexión.".into());
        }
        *self.cuenta.lock().unwrap() = Some(CuentaDeGoogle { refresh: Some("largo".into()), email: Some(EMAIL.into()), calendar_id: None, synced_at: None, leftover: None });
        Ok(())
    }
}

/// La carga de mentira: anota lo que se le pide; `correr` puede fallar o quedar esperando hasta que se la suelte.
#[derive(Default)]
struct CargaFalsa {
    pedidos: Mutex<Vec<&'static str>>,
    cargas: AtomicUsize,
    falla: Mutex<Option<ErrorDeGoogle>>,
    falla_al_borrar: Mutex<Option<ErrorDeGoogle>>,
    /// Con esto, la primera carga espera hasta que se la suelte.
    retener: AtomicBool,
    soltar: Notify,
}

impl CargaDeEntregas for Arc<CargaFalsa> {
    async fn correr(&self) -> Result<(), ErrorDeGoogle> {
        self.cargas.fetch_add(1, Ordering::SeqCst);
        if self.retener.swap(false, Ordering::SeqCst) {
            self.soltar.notified().await;
        }
        self.pedidos.lock().unwrap().push("cargar");
        self.falla.lock().unwrap().clone().map_or(Ok(()), Err)
    }

    fn cantidad(&self) -> i64 {
        4
    }

    fn olvidar(&self) -> Result<(), ErrorDeGoogle> {
        self.pedidos.lock().unwrap().push("olvidar");
        Ok(())
    }

    async fn borrar(&self) -> Result<(), ErrorDeGoogle> {
        self.pedidos.lock().unwrap().push("borrar calendario");
        self.falla_al_borrar.lock().unwrap().clone().map_or(Ok(()), Err)
    }
}

struct Prueba {
    cuenta: Arc<CuentaFalsa>,
    carga: Arc<CargaFalsa>,
    estados: Arc<Mutex<Vec<String>>>,
    calendario: CalendarioDeLaCuenta<Arc<CuentaFalsa>, Arc<CargaFalsa>>,
}

fn prueba(cuenta: Option<CuentaDeGoogle>, al_ingresar: AlIngresar) -> Prueba {
    let cuenta = Arc::new(CuentaFalsa { cuenta: Mutex::new(cuenta), al_ingresar });
    let carga = Arc::new(CargaFalsa::default());
    let reloj = Arc::new(|| DateTime::parse_from_rfc3339("2026-10-21T18:30:00.000Z").unwrap().with_timezone(&Local));
    let calendario = CalendarioDeLaCuenta::new(Some(cuenta.clone()), carga.clone(), reloj);
    let estados: Arc<Mutex<Vec<String>>> = Arc::default();
    let anotados = estados.clone();
    calendario.al_cambiar(move |estado| anotados.lock().unwrap().push(serde_json::to_value(estado).unwrap()["status"].as_str().unwrap().to_string()));
    Prueba { cuenta, carga, estados, calendario }
}

fn json_del(calendario: &CalendarioDeLaCuenta<Arc<CuentaFalsa>, Arc<CargaFalsa>>) -> Value {
    serde_json::to_value(calendario.estado()).unwrap()
}

use serde_json::Value;

#[test]
fn sin_el_cliente_de_google_no_se_puede_conectar() {
    let reloj = Arc::new(Local::now);
    let calendario: CalendarioDeLaCuenta<Arc<CuentaFalsa>, Arc<CargaFalsa>> = CalendarioDeLaCuenta::new(None, Arc::default(), reloj);

    assert_eq!(serde_json::to_value(calendario.estado()).unwrap(), json!({ "status": "unavailable" }));
    assert!(!calendario.empezar());
}

#[tokio::test]
async fn conectar_espera_la_autorizacion_carga_enseguida_y_guarda_cuando() {
    let p = prueba(None, AlIngresar::Autoriza);

    p.calendario.conectar().await;

    assert_eq!(*p.estados.lock().unwrap(), ["connecting", "connected", "connected"]);
    assert_eq!(*p.carga.pedidos.lock().unwrap(), ["olvidar", "cargar"]);
    assert_eq!(json_del(&p.calendario), json!({ "status": "connected", "email": EMAIL, "eventos": 4, "syncedAt": "2026-10-21T18:30:00.000Z", "error": null }));
    assert_eq!(p.cuenta.cuenta().unwrap().synced_at.as_deref(), Some("2026-10-21T18:30:00.000Z"));
}

#[tokio::test]
async fn cancelar_mientras_se_espera_deja_todo_como_estaba() {
    let p = prueba(None, AlIngresar::EsperaHastaCancelar);

    let conectando = p.calendario.conectar();
    let cancelar = async {
        while p.calendario.estado() != EstadoDelCalendario::Connecting {
            tokio::task::yield_now().await;
        }
        p.calendario.cancelar();
    };
    tokio::join!(conectando, cancelar);

    assert_eq!(json_del(&p.calendario), json!({ "status": "disconnected" }));
}

#[test]
fn al_abrir_la_app_sigue_como_quedo_conectada_con_el_permiso_vencido_o_con_el_calendario_sin_borrar() {
    let p = prueba(Some(conectada()), AlIngresar::Autoriza);
    assert!(p.calendario.empezar());
    assert_eq!(json_del(&p.calendario), json!({ "status": "connected", "email": EMAIL, "eventos": 4, "syncedAt": "2026-10-21T18:02:00.000Z", "error": null }));

    let p = prueba(Some(CuentaDeGoogle { refresh: None, ..conectada() }), AlIngresar::Autoriza);
    assert!(!p.calendario.empezar());
    assert_eq!(json_del(&p.calendario), json!({ "status": "expired", "email": EMAIL, "syncedAt": "2026-10-21T18:02:00.000Z" }));

    let sobrante = CuentaDeGoogle { refresh: None, email: Some(EMAIL.into()), calendar_id: None, synced_at: None, leftover: Some(Sobrante::Offline) };
    let p = prueba(Some(sobrante), AlIngresar::Autoriza);
    assert!(!p.calendario.empezar());
    assert_eq!(json_del(&p.calendario), json!({ "status": "leftover", "reason": "offline" }));
}

#[tokio::test]
async fn un_permiso_que_google_ya_no_acepta_pide_volver_a_conectar_y_otro_error_reintentar_despues() {
    let vencido = prueba(Some(conectada()), AlIngresar::Autoriza);
    *vencido.carga.falla.lock().unwrap() = Some(ErrorDeGoogle::Respuesta { estado: 401, mensaje: "vencido".into() });
    vencido.calendario.empezar();
    vencido.calendario.cargar().await;
    assert_eq!(json_del(&vencido.calendario), json!({ "status": "expired", "email": EMAIL, "syncedAt": "2026-10-21T18:02:00.000Z" }));

    let caido = prueba(Some(conectada()), AlIngresar::Autoriza);
    *caido.carga.falla.lock().unwrap() = Some(ErrorDeGoogle::Respuesta { estado: 500, mensaje: "caído".into() });
    caido.calendario.empezar();
    caido.calendario.cargar().await;
    let estado = json_del(&caido.calendario);
    assert_eq!(estado["status"], "connected");
    assert!(estado["error"].as_str().unwrap().contains("próxima vuelta"), "{estado}");
}

#[tokio::test]
async fn pedir_cargar_mientras_corre_otra_no_las_pisa_hace_una_mas_al_terminar() {
    let p = prueba(Some(conectada()), AlIngresar::Autoriza);
    p.calendario.empezar();
    p.carga.retener.store(true, Ordering::SeqCst);

    let primera = p.calendario.cargar();
    let segunda = p.calendario.cargar();
    let tercera = p.calendario.cargar();
    let soltar = async {
        while p.carga.cargas.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        p.carga.soltar.notify_one();
    };
    tokio::join!(primera, segunda, tercera, soltar);

    assert_eq!(p.carga.cargas.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn desconectar_con_otra_carga_pedida_no_la_deja_arrancar_en_el_medio() {
    let p = prueba(Some(conectada()), AlIngresar::Autoriza);
    p.calendario.empezar();
    p.carga.retener.store(true, Ordering::SeqCst);

    let primera = p.calendario.cargar();
    let pedida = async {
        while p.carga.cargas.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
        let pedida = p.calendario.cargar();
        let desconectar = p.calendario.desconectar();
        let soltar = async { p.carga.soltar.notify_one() };
        tokio::join!(pedida, desconectar, soltar);
    };
    tokio::join!(primera, pedida);

    assert_eq!(p.carga.cargas.load(Ordering::SeqCst), 1);
    assert_eq!(*p.carga.pedidos.lock().unwrap(), ["cargar", "borrar calendario"]);
    assert_eq!(json_del(&p.calendario), json!({ "status": "disconnected" }));
}

#[tokio::test]
async fn desconectar_borra_el_calendario_de_google_y_la_cuenta_de_la_pc() {
    let p = prueba(Some(conectada()), AlIngresar::Autoriza);
    p.calendario.empezar();

    p.calendario.desconectar().await;

    assert_eq!(json_del(&p.calendario), json!({ "status": "disconnected" }));
    assert!(p.carga.pedidos.lock().unwrap().contains(&"borrar calendario"));
    assert_eq!(p.cuenta.cuenta(), None);
}

#[tokio::test]
async fn sin_internet_al_desconectar_avisa_que_el_calendario_quedo_en_google_tambien_despues_de_reiniciar() {
    let p = prueba(Some(conectada()), AlIngresar::Autoriza);
    *p.carga.falla_al_borrar.lock().unwrap() = Some(ErrorDeGoogle::SinConexion);
    p.calendario.empezar();

    p.calendario.desconectar().await;

    assert_eq!(json_del(&p.calendario), json!({ "status": "leftover", "reason": "offline" }));
    // El id queda: si se vuelve a conectar la misma cuenta, sigue con ese calendario y no arma otro.
    let cuenta = p.cuenta.cuenta().unwrap();
    assert_eq!((cuenta.refresh, cuenta.calendar_id.as_deref(), cuenta.leftover), (None, Some("cal1"), Some(Sobrante::Offline)));

    p.calendario.descartar().await;
    assert_eq!(json_del(&p.calendario), json!({ "status": "disconnected" }));
    assert_eq!(p.cuenta.cuenta(), None);
}

#[tokio::test]
async fn con_el_permiso_vencido_el_calendario_no_se_puede_borrar_y_tambien_lo_avisa() {
    let p = prueba(Some(CuentaDeGoogle { refresh: None, ..conectada() }), AlIngresar::Autoriza);
    *p.carga.falla_al_borrar.lock().unwrap() = Some(ErrorDeGoogle::PermisoVencido);
    p.calendario.empezar();

    p.calendario.desconectar().await;

    assert_eq!(json_del(&p.calendario), json!({ "status": "leftover", "reason": "expired" }));
}
