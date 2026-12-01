//! Los casos de `tests/updates.test.ts`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use chrono::{Local, TimeZone};

use super::*;

/// El actualizador de mentira: anota lo que se le pide.
struct ActualizadorFalso {
    /// Lo que encuentra al buscar: por defecto, nada nuevo.
    nueva: Mutex<Result<Option<String>, String>>,
    progreso: Vec<u8>,
    falla_al_bajar: bool,
    falla_al_instalar: AtomicBool,
    busquedas: AtomicUsize,
    instalaciones: Mutex<Vec<bool>>,
}

impl ActualizadorFalso {
    fn con(nueva: Result<Option<&str>, &str>) -> Arc<ActualizadorFalso> {
        let nueva = nueva.map(|v| v.map(str::to_string)).map_err(str::to_string);
        Arc::new(ActualizadorFalso {
            nueva: Mutex::new(nueva),
            progreso: vec![10, 10, 42, 100],
            falla_al_bajar: false,
            falla_al_instalar: AtomicBool::new(false),
            busquedas: AtomicUsize::new(0),
            instalaciones: Mutex::default(),
        })
    }
}

impl Actualizador for Arc<ActualizadorFalso> {
    async fn buscar(&self) -> Result<Option<String>, String> {
        self.busquedas.fetch_add(1, Ordering::SeqCst);
        self.nueva.lock().unwrap().clone()
    }

    async fn bajar(&self, progreso: impl Fn(u8) + Send) -> Result<(), String> {
        for &p in &self.progreso {
            progreso(p);
        }
        if self.falla_al_bajar { Err("La firma no coincide".into()) } else { Ok(()) }
    }

    fn instalar(&self, reabrir: bool) -> Result<(), String> {
        self.instalaciones.lock().unwrap().push(reabrir);
        if self.falla_al_instalar.load(Ordering::SeqCst) { Err("ShellExecuteW failed with code 5".into()) } else { Ok(()) }
    }
}

const AHORA: &str = "2026-10-15T12:00:00.000-03:00";

fn reloj() -> RelojLocal {
    Arc::new(|| Local.timestamp_millis_opt(chrono::DateTime::parse_from_rfc3339(AHORA).unwrap().timestamp_millis()).unwrap())
}

fn servicio(actualizador: &Arc<ActualizadorFalso>) -> ActualizacionesDeLaApp<Arc<ActualizadorFalso>> {
    ActualizacionesDeLaApp::new(Some(actualizador.clone()), "0.2.0".into(), reloj(), || false)
}

fn ahora() -> Option<String> {
    Some(iso(reloj()().fixed_offset()))
}

/// Anota los estados por los que pasa.
fn anotar(servicio: &ActualizacionesDeLaApp<Arc<ActualizadorFalso>>) -> Arc<Mutex<Vec<EstadoDeActualizacion>>> {
    let estados = Arc::new(Mutex::new(Vec::new()));
    let anotados = estados.clone();
    servicio.al_cambiar(move |e| anotados.lock().unwrap().push(e.clone()));
    estados
}

#[tokio::test(start_paused = true)]
async fn busca_al_abrir_la_app_y_una_vez_por_dia() {
    let actualizador = ActualizadorFalso::con(Ok(None));
    let servicio = Arc::new(servicio(&actualizador));
    let corriendo = tokio::spawn({
        let servicio = servicio.clone();
        async move { servicio.correr().await }
    });

    tokio::time::sleep(Duration::from_millis(1)).await;
    assert_eq!(actualizador.busquedas.load(Ordering::SeqCst), 1);
    assert_eq!(servicio.estado(), EstadoDeActualizacion::Idle { current: "0.2.0".into(), checked_at: ahora() });

    tokio::time::sleep(CADA_DIA).await;
    assert_eq!(actualizador.busquedas.load(Ordering::SeqCst), 2);
    corriendo.abort();
}

#[tokio::test]
async fn una_version_nueva_se_baja_en_segundo_plano_y_lista_avisa() {
    let actualizador = ActualizadorFalso::con(Ok(Some("0.3.0")));
    let servicio = servicio(&actualizador);
    let estados = anotar(&servicio);
    let listas = Arc::new(Mutex::new(Vec::new()));
    let anotadas = listas.clone();
    servicio.al_estar_lista(move |v| anotadas.lock().unwrap().push(v.to_string()));

    let estado = servicio.buscar().await;

    assert_eq!(estado, EstadoDeActualizacion::Ready { current: "0.2.0".into(), latest: "0.3.0".into() });
    assert_eq!(*listas.lock().unwrap(), ["0.3.0"]);
    let bajando = |percent| EstadoDeActualizacion::Downloading { current: "0.2.0".into(), latest: "0.3.0".into(), percent };
    // El 10 llega dos veces y se avisa una.
    assert_eq!(
        *estados.lock().unwrap(),
        [
            EstadoDeActualizacion::Checking { current: "0.2.0".into() },
            bajando(0),
            bajando(10),
            bajando(42),
            bajando(100),
            EstadoDeActualizacion::Ready { current: "0.2.0".into(), latest: "0.3.0".into() },
        ]
    );
}

#[tokio::test]
async fn actualizar_instala_y_vuelve_a_abrir_la_app_y_al_salir_instala_sin_reabrir_sin_una_lista_no_hace_nada() {
    let actualizador = ActualizadorFalso::con(Ok(None));
    let servicio = servicio(&actualizador);
    servicio.buscar().await;
    assert!(!servicio.instalar());
    servicio.al_salir();
    assert!(actualizador.instalaciones.lock().unwrap().is_empty());

    *actualizador.nueva.lock().unwrap() = Ok(Some("0.3.0".into()));
    servicio.buscar().await;
    assert!(servicio.instalar());
    servicio.al_salir();
    assert_eq!(*actualizador.instalaciones.lock().unwrap(), [true, false]);
}

#[tokio::test]
async fn durante_una_entrega_no_instala_cerrar_la_app_la_cortaria() {
    let actualizador = ActualizadorFalso::con(Ok(Some("0.3.0")));
    let entregando = Arc::new(AtomicBool::new(true));
    let mirada = entregando.clone();
    let servicio = ActualizacionesDeLaApp::new(Some(actualizador.clone()), "0.2.0".into(), reloj(), move || mirada.load(Ordering::SeqCst));
    servicio.buscar().await;

    assert!(!servicio.se_puede_instalar());
    assert!(!servicio.instalar());
    servicio.al_salir();
    assert!(actualizador.instalaciones.lock().unwrap().is_empty());

    entregando.store(false, Ordering::SeqCst);
    assert!(servicio.se_puede_instalar());
    assert!(servicio.instalar());
}

#[tokio::test]
async fn si_actualizar_falla_al_salir_no_se_vuelve_a_intentar_con_el_mismo_instalador() {
    let actualizador = ActualizadorFalso::con(Ok(Some("0.3.0")));
    let servicio = servicio(&actualizador);
    servicio.buscar().await;
    actualizador.falla_al_instalar.store(true, Ordering::SeqCst);

    assert!(!servicio.instalar());
    servicio.al_salir();

    assert_eq!(*actualizador.instalaciones.lock().unwrap(), [true]);
    assert!(matches!(servicio.estado(), EstadoDeActualizacion::Error { .. }));
}

#[tokio::test]
async fn buscar_actualizaciones_no_vuelve_a_buscar_si_ya_hay_una_lista() {
    let actualizador = ActualizadorFalso::con(Ok(Some("0.3.0")));
    let servicio = servicio(&actualizador);
    servicio.buscar().await;
    servicio.buscar().await;

    assert_eq!(actualizador.busquedas.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn si_falla_la_busqueda_o_la_bajada_lo_dice() {
    let sin_conexion = servicio(&ActualizadorFalso::con(Err("Sin conexión")));
    assert_eq!(
        sin_conexion.buscar().await,
        EstadoDeActualizacion::Error { current: "0.2.0".into(), checked_at: ahora(), error: "Sin conexión".into() }
    );

    let mut falla = Arc::try_unwrap(ActualizadorFalso::con(Ok(Some("0.3.0")))).ok().unwrap();
    falla.falla_al_bajar = true;
    let falla = servicio(&Arc::new(falla));
    assert_eq!(
        falla.buscar().await,
        EstadoDeActualizacion::Error { current: "0.2.0".into(), checked_at: ahora(), error: "La firma no coincide".into() }
    );
    assert!(!falla.instalar());
}

#[tokio::test(start_paused = true)]
async fn si_la_busqueda_falla_vuelve_a_intentar_al_rato_y_no_recien_al_otro_dia() {
    let actualizador = ActualizadorFalso::con(Err("getaddrinfo ENOTFOUND github.com"));
    let servicio = Arc::new(servicio(&actualizador));
    let corriendo = tokio::spawn({
        let servicio = servicio.clone();
        async move { servicio.correr().await }
    });
    tokio::time::sleep(Duration::from_millis(1)).await;

    *actualizador.nueva.lock().unwrap() = Ok(None);
    tokio::time::sleep(REINTENTO).await;

    assert_eq!(actualizador.busquedas.load(Ordering::SeqCst), 2);
    assert!(matches!(servicio.estado(), EstadoDeActualizacion::Idle { .. }));
    corriendo.abort();
}

#[tokio::test(start_paused = true)]
async fn si_falla_un_buscar_actualizaciones_la_busqueda_automatica_tambien_se_reintenta_al_rato() {
    let actualizador = ActualizadorFalso::con(Ok(None));
    let servicio = Arc::new(servicio(&actualizador));
    let corriendo = tokio::spawn({
        let servicio = servicio.clone();
        async move { servicio.correr().await }
    });
    tokio::time::sleep(Duration::from_millis(1)).await;

    *actualizador.nueva.lock().unwrap() = Err("Sin conexión".into());
    servicio.buscar().await;
    *actualizador.nueva.lock().unwrap() = Ok(None);
    // La búsqueda automática se replanea recién cuando le toca correr: un poco después que este reloj.
    tokio::time::sleep(REINTENTO + Duration::from_millis(1)).await;

    assert_eq!(actualizador.busquedas.load(Ordering::SeqCst), 3);
    assert!(matches!(servicio.estado(), EstadoDeActualizacion::Idle { .. }));
    corriendo.abort();
}

#[tokio::test]
async fn en_desarrollo_no_busca_nada() {
    let servicio = ActualizacionesDeLaApp::<Arc<ActualizadorFalso>>::new(None, "0.2.0".into(), reloj(), || false);
    servicio.correr().await;

    assert_eq!(servicio.buscar().await, EstadoDeActualizacion::Disabled { current: "0.2.0".into() });
    assert!(!servicio.instalar());
}

#[test]
fn el_estado_llega_a_la_ventana_como_update_state() {
    let json = |e: EstadoDeActualizacion| serde_json::to_value(e).unwrap();
    assert_eq!(
        json(EstadoDeActualizacion::Idle { current: "0.2.0".into(), checked_at: None }),
        serde_json::json!({ "status": "idle", "current": "0.2.0", "checkedAt": null })
    );
    assert_eq!(
        json(EstadoDeActualizacion::Downloading { current: "0.2.0".into(), latest: "0.3.0".into(), percent: 42 }),
        serde_json::json!({ "status": "downloading", "current": "0.2.0", "latest": "0.3.0", "percent": 42 })
    );
    assert_eq!(
        json(EstadoDeActualizacion::Error { current: "0.2.0".into(), checked_at: Some("x".into()), error: "e".into() }),
        serde_json::json!({ "status": "error", "current": "0.2.0", "checkedAt": "x", "error": "e" })
    );
}
