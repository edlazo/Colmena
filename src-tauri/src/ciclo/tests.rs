//! Los casos de `tests/sync-loop.test.ts`, con el reloj de tokio detenido: el tiempo avanza solo cuando el
//! test lo pide.

use std::time::Duration;

use chrono::TimeZone;
use tokio::time::Instant;

use super::*;
use crate::cifrado::clave_nueva;
use crate::vuelta::Resumen;

const SEGUNDO: Duration = Duration::from_secs(1);
const MINUTO: Duration = Duration::from_secs(60);

fn a_las(dia: u32, hora: u32, minuto: u32, segundo: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, dia, hora, minuto, segundo).unwrap()
}

fn hoy(hora: u32, minuto: u32) -> DateTime<Local> {
    a_las(14, hora, minuto, 0)
}

#[derive(Default)]
struct Anotado {
    ultima: Option<DateTime<Local>>,
    falla: bool,
}

#[derive(Clone, Default)]
struct HistorialEnMemoria(Arc<Mutex<Anotado>>);

impl HistorialDeVueltas for HistorialEnMemoria {
    fn ultima_vuelta(&self) -> Option<DateTime<Local>> {
        self.0.lock().unwrap().ultima
    }

    fn anotar_vuelta(&self, momento: DateTime<Local>) -> Result<(), String> {
        let mut anotado = self.0.lock().unwrap();
        if anotado.falla {
            return Err("no se pudo guardar".into());
        }
        anotado.ultima = Some(momento);
        Ok(())
    }
}

/// Qué hace la vuelta de mentira.
#[derive(Clone)]
enum Comportamiento {
    Bien,
    Falla,
    Incompleta,
    /// Queda en curso hasta que el test la suelta.
    Espera(Arc<Notify>),
}

struct Prueba {
    ciclo: Arc<Ciclo>,
    historial: HistorialEnMemoria,
    vueltas: Arc<Mutex<Vec<(DateTime<Local>, CancellationToken)>>>,
    estados: Arc<Mutex<Vec<EstadoDeLaSincronizacion>>>,
    comportamiento: Arc<Mutex<Comportamiento>>,
    /// Un salto del reloj de la PC, como volver de una suspensión, sin que corran las esperas.
    salto: Arc<Mutex<chrono::Duration>>,
}

/// Azar clavado en la mitad: 9 segundos de espera al abrir, intervalo de 20 minutos, primera vuelta 07:10,
/// última 22:50 y pausa de 13:00 a 13:45.
fn prueba(ahora: DateTime<Local>, ultima: Option<DateTime<Local>>, automatico: bool) -> Prueba {
    let historial = HistorialEnMemoria::default();
    historial.0.lock().unwrap().ultima = ultima;
    let salto = Arc::new(Mutex::new(chrono::Duration::zero()));
    let desde = Instant::now();
    let salto_del_reloj = salto.clone();
    let reloj: RelojLocal =
        Arc::new(move || ahora + *salto_del_reloj.lock().unwrap() + chrono::Duration::from_std(desde.elapsed()).unwrap());
    let vueltas = Arc::new(Mutex::new(vec![]));
    let comportamiento = Arc::new(Mutex::new(Comportamiento::Bien));
    let (anotadas, que_hacer, reloj_de_la_vuelta) = (vueltas.clone(), comportamiento.clone(), reloj.clone());
    let vuelta: CorrerVuelta = Box::new(move |cortar| {
        anotadas.lock().unwrap().push((reloj_de_la_vuelta(), cortar));
        let que_hacer = que_hacer.lock().unwrap().clone();
        Box::pin(async move {
            match que_hacer {
                Comportamiento::Bien => Ok(()),
                Comportamiento::Falla => Err(ErrorDeVuelta::Lectura(crate::cliente::ErrorDeLectura::Pedido(
                    crate::sesion_frenada::ErrorDePedido::Inesperada("MIeL no respondió".into()),
                ))),
                Comportamiento::Incompleta => Err(ErrorDeVuelta::Incompleta {
                    fallidas: vec!["foro de Álgebra (la página cambió)".into()],
                    resumen: Resumen { paginas: 3, novedades: 0, completa: false },
                }),
                Comportamiento::Espera(soltar) => {
                    soltar.notified().await;
                    Ok(())
                }
            }
        })
    });
    let mut ciclo = Ciclo::new(
        Horarios::new(Box::new(|| 0.5)),
        vuelta,
        Box::new(historial.clone()),
        automatico,
        reloj,
        Handle::current(),
    );
    let estados = Arc::new(Mutex::new(vec![]));
    let avisados = estados.clone();
    ciclo.al_cambiar(move |estado| avisados.lock().unwrap().push(estado.clone()));
    Prueba { ciclo: Arc::new(ciclo), historial, vueltas, estados, comportamiento, salto }
}

impl Prueba {
    fn vueltas(&self) -> usize {
        self.vueltas.lock().unwrap().len()
    }

    fn ultima(&self) -> Option<DateTime<Local>> {
        self.historial.0.lock().unwrap().ultima
    }

    fn hacer(&self, comportamiento: Comportamiento) {
        *self.comportamiento.lock().unwrap() = comportamiento;
    }

    fn saltar_a(&self, momento: DateTime<Local>, ahora: DateTime<Local>) {
        *self.salto.lock().unwrap() += momento - ahora;
    }
}

/// Deja pasar el tiempo y que corran las tareas que se despertaron.
async fn avanzar(cuanto: Duration) {
    tokio::time::sleep(cuanto).await;
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

fn esperando_hasta(estado: &EstadoDeLaSincronizacion) -> Option<String> {
    match estado {
        EstadoDeLaSincronizacion::Esperando { proxima, .. } => Some(proxima.clone()),
        _ => None,
    }
}

fn texto(momento: DateTime<Local>) -> Option<String> {
    Some(iso(momento.fixed_offset()))
}

fn ultimo_error(estado: &EstadoDeLaSincronizacion) -> Option<String> {
    match estado {
        EstadoDeLaSincronizacion::Esperando { ultimo_error, .. } | EstadoDeLaSincronizacion::SoloManual { ultimo_error, .. } => {
            ultimo_error.clone()
        }
        _ => None,
    }
}

#[tokio::test(start_paused = true)]
async fn al_empezar_de_dia_sincroniza_a_los_pocos_segundos_y_despues_cada_intervalo() {
    let p = prueba(hoy(10, 0), None, true);

    p.ciclo.empezar();
    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(a_las(14, 10, 0, 9)));

    avanzar(9 * SEGUNDO).await;
    assert_eq!(p.vueltas(), 1);
    assert_eq!(p.ultima(), Some(a_las(14, 10, 0, 9)));
    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(a_las(14, 10, 20, 9)));

    avanzar(20 * MINUTO).await;
    assert_eq!(p.vueltas(), 2);
}

#[tokio::test(start_paused = true)]
async fn avisa_cada_cambio_de_estado() {
    let p = prueba(hoy(10, 0), None, true);

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    let estados = p.estados.lock().unwrap().clone();
    assert_eq!(estados.len(), 3);
    assert!(matches!(estados[0], EstadoDeLaSincronizacion::Esperando { .. }));
    assert_eq!(estados[1], EstadoDeLaSincronizacion::Corriendo { manual: false, ultima: None });
    assert!(matches!(&estados[2], EstadoDeLaSincronizacion::Esperando { ultima, ultimo_error: None, .. } if *ultima == texto(a_las(14, 10, 0, 9))));
}

#[tokio::test(start_paused = true)]
async fn de_noche_no_sincroniza_hasta_la_primera_vuelta_de_la_manana() {
    let p = prueba(hoy(2, 0), None, true);

    p.ciclo.empezar();
    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(hoy(7, 10)));

    avanzar(5 * 60 * MINUTO + 9 * MINUTO).await;
    assert_eq!(p.vueltas(), 0);
    avanzar(MINUTO).await;
    assert_eq!(p.vueltas(), 1);
}

#[tokio::test(start_paused = true)]
async fn si_al_abrir_la_ultima_vuelta_fue_hace_muy_poco_no_la_repite() {
    let p = prueba(hoy(10, 0), Some(hoy(9, 55)), true);

    p.ciclo.empezar();
    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(hoy(10, 15)));

    avanzar(14 * MINUTO).await;
    assert_eq!(p.vueltas(), 0);
}

#[tokio::test(start_paused = true)]
async fn la_vuelta_de_apertura_corre_aunque_sea_hora_de_pausa_y_las_siguientes_esperan() {
    let p = prueba(hoy(13, 10), None, true);

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    assert_eq!(p.vueltas(), 1);
    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(hoy(13, 45)));
}

#[tokio::test(start_paused = true)]
async fn si_el_aviso_llega_cuando_ya_es_de_noche_espera_a_la_manana() {
    let p = prueba(a_las(14, 22, 59, 55), None, true);

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    assert_eq!(p.vueltas(), 0);
    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(a_las(15, 7, 10, 0)));
}

#[tokio::test(start_paused = true)]
async fn una_vuelta_que_falla_deja_el_motivo_y_no_frena_las_siguientes() {
    let p = prueba(hoy(10, 0), None, true);
    p.hacer(Comportamiento::Falla);

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;
    assert_eq!(ultimo_error(&p.ciclo.estado()).as_deref(), Some("MIeL no respondió"));

    p.hacer(Comportamiento::Bien);
    avanzar(20 * MINUTO).await;
    assert_eq!(p.vueltas(), 2);
    assert!(matches!(p.ciclo.estado(), EstadoDeLaSincronizacion::Esperando { ultimo_error: None, .. }));
}

#[tokio::test(start_paused = true)]
async fn una_vuelta_que_falla_entera_no_cuenta_como_sincronizacion() {
    let p = prueba(hoy(10, 0), Some(hoy(9, 0)), true);
    p.hacer(Comportamiento::Falla);

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    assert_eq!(p.ultima(), Some(hoy(9, 0)));
    let estado = p.ciclo.estado();
    assert!(matches!(&estado, EstadoDeLaSincronizacion::Esperando { ultima, .. } if *ultima == texto(hoy(9, 0))));
    assert_eq!(ultimo_error(&estado).as_deref(), Some("MIeL no respondió"));
}

#[tokio::test(start_paused = true)]
async fn una_vuelta_a_la_que_le_fallo_una_seccion_si_cuenta_y_muestra_cual_fallo() {
    let p = prueba(hoy(10, 0), None, true);
    p.hacer(Comportamiento::Incompleta);

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    assert_eq!(p.ultima(), Some(a_las(14, 10, 0, 9)));
    assert_eq!(ultimo_error(&p.ciclo.estado()).as_deref(), Some("No se pudo leer una sección: foro de Álgebra (la página cambió)"));
}

#[tokio::test(start_paused = true)]
async fn si_no_se_puede_anotar_la_vuelta_lo_informa_y_sigue() {
    let p = prueba(hoy(10, 0), None, true);
    p.historial.0.lock().unwrap().falla = true;

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    assert!(matches!(p.ciclo.estado(), EstadoDeLaSincronizacion::Esperando { .. }));
    assert_eq!(ultimo_error(&p.ciclo.estado()).as_deref(), Some("no se pudo guardar"));
}

#[tokio::test(start_paused = true)]
async fn la_vuelta_manual_corre_en_el_momento_tambien_de_noche_y_despues_vuelve_al_horario() {
    let p = prueba(hoy(2, 0), None, true);
    p.ciclo.empezar();

    let estado = p.ciclo.sincronizar_ahora().await;

    assert_eq!(p.vueltas(), 1);
    assert!(p.estados.lock().unwrap().contains(&EstadoDeLaSincronizacion::Corriendo { manual: true, ultima: None }));
    assert_eq!(esperando_hasta(&estado), texto(hoy(7, 10)));
}

#[tokio::test(start_paused = true)]
async fn no_arranca_otra_vuelta_si_ya_hay_una_en_curso() {
    let p = prueba(hoy(10, 0), None, true);
    let soltar = Arc::new(Notify::new());
    p.hacer(Comportamiento::Espera(soltar.clone()));
    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    let ciclo = p.ciclo.clone();
    let manual = tokio::spawn(async move { ciclo.sincronizar_ahora().await });
    avanzar(Duration::ZERO).await;
    soltar.notify_waiters();
    manual.await.unwrap();

    assert_eq!(p.vueltas(), 1);
}

#[tokio::test(start_paused = true)]
async fn sin_sesion_iniciada_la_vuelta_manual_no_hace_nada() {
    let p = prueba(hoy(10, 0), None, true);

    assert_eq!(p.ciclo.sincronizar_ahora().await, EstadoDeLaSincronizacion::Detenida);
    assert_eq!(p.vueltas(), 0);
}

#[tokio::test(start_paused = true)]
async fn detener_cancela_la_espera() {
    let p = prueba(hoy(10, 0), None, true);
    p.ciclo.empezar();

    p.ciclo.detener().await;
    avanzar(60 * MINUTO).await;

    assert_eq!(p.ciclo.estado(), EstadoDeLaSincronizacion::Detenida);
    assert_eq!(p.vueltas(), 0);
}

#[tokio::test(start_paused = true)]
async fn una_vuelta_lanzada_justo_antes_de_detener_no_corre() {
    let p = prueba(hoy(10, 0), None, true);
    p.ciclo.empezar();

    // El temporizador vence y lanza la vuelta; antes de que arranque, se detiene (como al cerrar sesión).
    p.ciclo.al_vencer();
    p.ciclo.detener().await;
    avanzar(60 * MINUTO).await;

    assert_eq!(p.vueltas(), 0);
    assert_eq!(p.ciclo.estado(), EstadoDeLaSincronizacion::Detenida);
}

#[tokio::test(start_paused = true)]
async fn detener_corta_la_vuelta_en_curso_sin_anotarla_ni_programar_otra_y_espera_a_que_termine() {
    let p = prueba(hoy(10, 0), None, true);
    let soltar = Arc::new(Notify::new());
    p.hacer(Comportamiento::Espera(soltar.clone()));
    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    let ciclo = p.ciclo.clone();
    let deteniendo = tokio::spawn(async move { ciclo.detener().await });
    avanzar(Duration::ZERO).await;
    assert!(p.vueltas.lock().unwrap()[0].1.is_cancelled());
    assert!(!deteniendo.is_finished(), "termina recién cuando termina la vuelta");

    soltar.notify_waiters();
    deteniendo.await.unwrap();
    avanzar(60 * MINUTO).await;

    assert_eq!(p.ciclo.estado(), EstadoDeLaSincronizacion::Detenida);
    assert_eq!(p.ultima(), None);
    assert_eq!(p.vueltas(), 1);
}

#[tokio::test(start_paused = true)]
async fn se_puede_volver_a_empezar() {
    let p = prueba(hoy(10, 0), None, true);
    p.ciclo.empezar();
    p.ciclo.detener().await;

    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    assert_eq!(p.vueltas(), 1);
}

#[tokio::test(start_paused = true)]
async fn al_volver_de_una_suspension_larga_sincroniza_enseguida_si_es_de_dia() {
    let p = prueba(hoy(10, 0), None, true);
    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    p.saltar_a(hoy(15, 0), a_las(14, 10, 0, 9));
    p.ciclo.refrescar();

    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(a_las(14, 15, 0, 9)));
    avanzar(9 * SEGUNDO).await;
    assert_eq!(p.vueltas(), 2);
}

#[tokio::test(start_paused = true)]
async fn al_volver_de_noche_espera_a_la_manana() {
    let p = prueba(hoy(22, 0), None, true);
    p.ciclo.empezar();
    avanzar(9 * SEGUNDO).await;

    p.saltar_a(a_las(15, 3, 0, 0), a_las(14, 22, 0, 9));
    p.ciclo.refrescar();

    assert_eq!(esperando_hasta(&p.ciclo.estado()), texto(a_las(15, 7, 10, 0)));
}

#[tokio::test(start_paused = true)]
async fn con_la_sincronizacion_automatica_apagada_queda_esperando_el_boton() {
    let p = prueba(hoy(10, 0), None, false);

    p.ciclo.empezar();
    avanzar(24 * 60 * MINUTO).await;

    assert_eq!(p.ciclo.estado(), EstadoDeLaSincronizacion::SoloManual { ultima: None, ultimo_error: None });
    assert_eq!(p.vueltas(), 0);

    // Al volver de una suspensión tampoco sincroniza.
    p.ciclo.refrescar();
    avanzar(60 * MINUTO).await;
    assert_eq!(p.vueltas(), 0);
}

#[tokio::test(start_paused = true)]
async fn apagada_la_vuelta_manual_corre_igual_y_despues_vuelve_a_esperar_el_boton() {
    let p = prueba(hoy(2, 0), None, false);
    p.ciclo.empezar();

    let estado = p.ciclo.sincronizar_ahora().await;
    avanzar(12 * 60 * MINUTO).await;

    assert_eq!(p.vueltas(), 1);
    assert_eq!(estado, EstadoDeLaSincronizacion::SoloManual { ultima: texto(hoy(2, 0)), ultimo_error: None });
}

#[test]
fn el_historial_en_la_base_anota_la_ultima_vuelta_y_una_fecha_ilegible_es_como_ninguna() {
    let carpeta = std::env::temp_dir().join(format!("colmena-ciclo-historial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&carpeta);
    let reloj: crate::base::Reloj = Arc::new(|| chrono::Local::now().fixed_offset());
    let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), reloj).unwrap()));
    let historial = HistorialEnLaBase(base.clone());
    assert_eq!(historial.ultima_vuelta(), None);

    historial.anotar_vuelta(hoy(10, 0)).unwrap();
    assert_eq!(historial.ultima_vuelta(), Some(hoy(10, 0)));

    base.lock().unwrap().escribir(|tx| tx.execute("UPDATE ajustes SET valor = 'ayer' WHERE clave = 'ultima_vuelta'", [])).unwrap();
    assert_eq!(historial.ultima_vuelta(), None);
}
