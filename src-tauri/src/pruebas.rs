//! El modo pruebas: con `npm run dev:rust`, Colmena (Rust) deja el modo espejo y entra al MIeL falso
//! (`scripts/fake-miel.mjs`) con su propia sesión, su freno y su base, en una carpeta de datos aparte.
//! Solo existe en desarrollo y solo acepta un MIeL en esta misma PC: hasta el cambio final, Colmena
//! (Rust) no le habla al MIeL real.

use std::error::Error;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, FixedOffset};

use tauri::{AppHandle, Emitter, Url};

use crate::archivo_protegido::ArchivoProtegido;
use crate::base::{abrir_la_base, Base, Reloj};
use crate::ciclo::{Ciclo, CorrerVuelta, HistorialEnLaBase};
use crate::cliente::ClienteMiel;
use crate::credenciales::ArchivoDeCredenciales;
use crate::cuenta::DatosEnLaBase;
use crate::freno::{EstadoDelFreno, Freno};
use crate::guardado::Guardado;
use crate::horarios::Horarios;
use crate::registro::RegistroEnLaBase;
use crate::servicio_de_sesion::{EstadoDeSesion, PaginasDeLaSesion, ServicioDeSesion};
use crate::sesion::SesionMiel;
use crate::sesion_frenada::SesionFrenada;
use crate::vuelta::{azar, ErrorDeVuelta, Esperar, Vuelta};

/// La variable con la dirección del MIeL falso, que pone `scripts/dev-rust.mjs`.
const VARIABLE: &str = "COLMENA_MIEL";

/// El idioma de la interfaz como lo informa Chrome en Windows en español de Argentina. En el cambio
/// final hay que leerlo de Windows, como `app.getLocale()`.
const IDIOMA: &str = "es-419";

pub struct Pruebas {
    pub servicio: Arc<ServicioDeSesion<SesionMiel>>,
    pub ciclo: Arc<Ciclo>,
    pub freno: Arc<Mutex<Freno>>,
    pub base: Arc<Mutex<Base>>,
}

/// La dirección del MIeL falso, si la app corre en desarrollo y la variable apunta a esta misma PC.
pub fn miel_falso() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    origen_local(&std::env::var(VARIABLE).ok()?)
}

/// El origen (`http://127.0.0.1:4010`) de una dirección en esta misma PC; `None` si es otra.
fn origen_local(direccion: &str) -> Option<String> {
    let url = Url::parse(direccion).ok()?;
    let local = matches!(url.host_str()?, "127.0.0.1" | "localhost" | "[::1]");
    (local && matches!(url.scheme(), "http" | "https")).then(|| url.origin().ascii_serialization())
}

/// Arma la sesión, el freno y la base del modo pruebas en `carpeta`, y retoma la sesión guardada.
pub fn armar(app: &AppHandle, carpeta: &Path, miel: String) -> Result<Pruebas, Box<dyn Error>> {
    let ventana = app.clone();
    let freno = Freno::abrir(
        Box::new(ArchivoProtegido::new(carpeta.join("freno.bin"))),
        Box::new(chrono::Local::now),
        Box::new(|err| eprintln!("No se pudo guardar el estado del freno de emergencia: {err}")),
    );
    let freno = Arc::new(Mutex::new(freno));
    let base = Arc::new(Mutex::new(abrir_la_base(carpeta, Arc::new(|| chrono::Local::now().fixed_offset()))?));

    let sesion = SesionMiel::new(&miel, IDIOMA, ArchivoProtegido::new(carpeta.join("sesion.bin")))?;
    let registro = Box::new(RegistroEnLaBase::new(base.clone()));
    let mut servicio = ServicioDeSesion::new(
        ClienteMiel::new(SesionFrenada::new(sesion, freno.clone()).con_registro(registro)),
        ArchivoDeCredenciales(ArchivoProtegido::new(carpeta.join("credenciales.bin"))),
        Box::new(DatosEnLaBase(base.clone())),
        // Los dos MIeL, el de la carrera y el de ingreso, son el mismo MIeL falso.
        Box::new(move |_| miel.clone()),
    );
    let freno_de_la_sesion = freno.clone();
    // El ciclo se arma después del servicio, porque sus vueltas usan la sesión.
    let ciclo_de_la_sesion: Arc<OnceLock<Arc<Ciclo>>> = Arc::default();
    let ciclo_para_el_servicio = ciclo_de_la_sesion.clone();
    servicio.al_cambiar(move |estado| {
        let _ = ventana.emit("auth:changed", estado);
        if let Some(motivo) = motivo_para_frenar(estado) {
            freno_de_la_sesion.lock().unwrap().frenar(motivo.to_string(), None);
        }
        let Some(ciclo) = ciclo_para_el_servicio.get().cloned() else { return };
        match para_el_ciclo(estado) {
            ParaElCiclo::Empezar => ciclo.empezar(),
            ParaElCiclo::Detener => {
                tauri::async_runtime::spawn(async move { ciclo.detener().await });
            }
            ParaElCiclo::Nada => {}
        }
    });
    let servicio = Arc::new(servicio);
    let ciclo = armar_el_ciclo(app, servicio.clone(), freno.clone(), base.clone());
    let _ = ciclo_de_la_sesion.set(ciclo.clone());

    let ventana = app.clone();
    let servicio_del_freno = servicio.clone();
    let (avisar_cambio, cambios) = mpsc::channel();
    let mut freno_abierto = freno.lock().unwrap();
    let anterior = Mutex::new(freno_abierto.estado());
    freno_abierto.al_cambiar(move |estado| {
        let _ = ventana.emit("brake:changed", estado);
        let _ = avisar_cambio.send(());
        let mut anterior = anterior.lock().unwrap();
        if hay_que_retomar(&anterior, estado, &servicio_del_freno.estado()) {
            let servicio = servicio_del_freno.clone();
            tauri::async_runtime::spawn(async move { servicio.retomar().await });
        }
        *anterior = estado.clone();
    });
    drop(freno_abierto);

    // Un freno con hora de fin se levanta al consultarlo: se lo consulta a esa hora, así la ventana se
    // entera a tiempo. Cada cambio del freno despierta al hilo para que mire la hora nueva.
    let freno_que_vence = freno.clone();
    std::thread::spawn(move || loop {
        let vence = freno_que_vence.lock().unwrap().vence_el();
        match espera_hasta(vence, chrono::Local::now().fixed_offset()) {
            Some(espera) => {
                if let Err(RecvTimeoutError::Disconnected) = cambios.recv_timeout(espera) {
                    return;
                }
            }
            None => {
                if cambios.recv().is_err() {
                    return;
                }
            }
        }
        freno_que_vence.lock().unwrap().estado();
    });

    let servicio_al_abrir = servicio.clone();
    tauri::async_runtime::spawn(async move { servicio_al_abrir.retomar().await });
    Ok(Pruebas { servicio, ciclo, freno, base })
}

/// El ciclo de vueltas del modo pruebas: sincroniza solo, en sus horarios, contra el MIeL falso.
fn armar_el_ciclo(app: &AppHandle, servicio: Arc<ServicioDeSesion<SesionMiel>>, freno: Arc<Mutex<Freno>>, base: Arc<Mutex<Base>>) -> Arc<Ciclo> {
    let reloj: Reloj = Arc::new(|| chrono::Local::now().fixed_offset());
    let esperar: Esperar = Box::new(|espera| Box::pin(tokio::time::sleep(espera)));
    let vuelta = Arc::new(tokio::sync::Mutex::new(Vuelta::new(Guardado::new(base.clone(), reloj.clone()), reloj, esperar, azar())));
    let ventana = app.clone();
    let correr: CorrerVuelta = Box::new(move |cortar| {
        let (vuelta, servicio, freno, ventana) = (vuelta.clone(), servicio.clone(), freno.clone(), ventana.clone());
        Box::pin(async move {
            // Sin conexión al abrir la app, la sesión se vuelve a intentar en cada vuelta.
            let adentro = |estado: EstadoDeSesion| matches!(estado, EstadoDeSesion::Adentro { .. });
            if !adentro(servicio.estado()) && !adentro(servicio.retomar().await) {
                return Err(ErrorDeVuelta::SinSesion);
            }
            freno.lock().unwrap().empezar_vuelta();
            servicio.con_el_cliente(async |cliente| cliente.sesion().juntar_el_registro()).await;
            let mut paginas = PaginasDeLaSesion(servicio.clone());
            let recuperar = async || adentro(servicio.retomar().await);
            let resultado = vuelta.lock().await.correr(&mut paginas, recuperar, &cortar).await;
            freno.lock().unwrap().terminar_vuelta();
            servicio.con_el_cliente(async |cliente| cliente.sesion().guardar_el_registro()).await;
            // También si falló alguna sección: lo que sí se leyó ya está guardado.
            if !cortar.is_cancelled() {
                servicio.refrescar_nombre();
                for aviso in ["panel:changed", "materias:changed", "notifications:changed"] {
                    let _ = ventana.emit(aviso, ());
                }
            }
            resultado.map(|_| ())
        })
    });
    let tauri::async_runtime::RuntimeHandle::Tokio(tareas) = tauri::async_runtime::handle();
    let mut ciclo = Ciclo::new(
        Horarios::new(azar()),
        correr,
        Box::new(HistorialEnLaBase(base)),
        true,
        Arc::new(chrono::Local::now),
        tareas,
    );
    let ventana = app.clone();
    ciclo.al_cambiar(move |estado| {
        let _ = ventana.emit("sync:changed", estado);
    });
    Arc::new(ciclo)
}

/// Un rechazo de las credenciales guardadas activa el freno: repetir el intento podría bloquear la
/// cuenta. Uno escrito a mano no: los intentos manuales ya cuentan para el límite de inicios de sesión
/// por hora, y un error de tipeo no obliga a tocar "Reanudar".
fn motivo_para_frenar(estado: &EstadoDeSesion) -> Option<&'static str> {
    match estado {
        EstadoDeSesion::Rechazado { manual: false, .. } => Some("MIeL rechazó el usuario o la contraseña guardados."),
        EstadoDeSesion::Bloqueado { .. } => Some("MIeL informó que el usuario está bloqueado."),
        _ => None,
    }
}

/// Qué hace el ciclo de vueltas cuando cambia la sesión.
#[derive(Debug, PartialEq, Eq)]
enum ParaElCiclo {
    Empezar,
    Detener,
    Nada,
}

/// Con sesión (o sin conexión, que se reintenta en cada vuelta) se sincroniza; sin sesión, no. Mientras
/// entra, sigue como estaba.
fn para_el_ciclo(estado: &EstadoDeSesion) -> ParaElCiclo {
    match estado {
        EstadoDeSesion::Adentro { .. } | EstadoDeSesion::SinConexion { .. } => ParaElCiclo::Empezar,
        EstadoDeSesion::Entrando { .. } => ParaElCiclo::Nada,
        EstadoDeSesion::Afuera { .. } | EstadoDeSesion::Rechazado { .. } | EstadoDeSesion::Bloqueado { .. } => ParaElCiclo::Detener,
    }
}

/// Al reanudar, si la sesión había quedado sin conexión, se vuelve a intentar.
fn hay_que_retomar(anterior: &EstadoDelFreno, estado: &EstadoDelFreno, sesion: &EstadoDeSesion) -> bool {
    *estado == EstadoDelFreno::EnMarcha
        && *anterior != EstadoDelFreno::EnMarcha
        && matches!(sesion, EstadoDeSesion::SinConexion { .. })
}

/// Cuánto falta para que venza el freno: cero si ya venció, `None` si no vence solo.
fn espera_hasta(vence: Option<DateTime<FixedOffset>>, ahora: DateTime<FixedOffset>) -> Option<Duration> {
    vence.map(|vence| (vence - ahora).to_std().unwrap_or(Duration::ZERO))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frena_si_miel_rechaza_las_credenciales_guardadas_o_bloquea_la_cuenta_pero_no_por_un_error_de_tipeo() {
        let rechazo = |manual| EstadoDeSesion::Rechazado { usuario: "alumno".into(), manual };
        assert_eq!(motivo_para_frenar(&rechazo(false)), Some("MIeL rechazó el usuario o la contraseña guardados."));
        assert_eq!(motivo_para_frenar(&rechazo(true)), None);
        let bloqueado = EstadoDeSesion::Bloqueado { usuario: "alumno".into() };
        assert_eq!(motivo_para_frenar(&bloqueado), Some("MIeL informó que el usuario está bloqueado."));
        assert_eq!(motivo_para_frenar(&EstadoDeSesion::Afuera { detalle: None }), None);
    }

    #[test]
    fn sincroniza_con_sesion_o_sin_conexion_y_se_detiene_sin_sesion() {
        let usuario = || "alumno".to_string();
        assert_eq!(para_el_ciclo(&EstadoDeSesion::Adentro { usuario: usuario(), nombre: None }), ParaElCiclo::Empezar);
        let sin_conexion = EstadoDeSesion::SinConexion { usuario: usuario(), detalle: "x".into(), nombre: None };
        assert_eq!(para_el_ciclo(&sin_conexion), ParaElCiclo::Empezar);
        assert_eq!(para_el_ciclo(&EstadoDeSesion::Entrando { usuario: usuario() }), ParaElCiclo::Nada);
        assert_eq!(para_el_ciclo(&EstadoDeSesion::Afuera { detalle: None }), ParaElCiclo::Detener);
        assert_eq!(para_el_ciclo(&EstadoDeSesion::Rechazado { usuario: usuario(), manual: false }), ParaElCiclo::Detener);
        assert_eq!(para_el_ciclo(&EstadoDeSesion::Bloqueado { usuario: usuario() }), ParaElCiclo::Detener);
    }

    #[test]
    fn al_reanudar_vuelve_a_intentar_solo_si_la_sesion_quedo_sin_conexion() {
        let frenado = EstadoDelFreno::Frenado { motivo: "x".into(), desde: "2026-10-14T13:00:00.000Z".into(), hasta: None };
        let en_marcha = EstadoDelFreno::EnMarcha;
        let sin_conexion = EstadoDeSesion::SinConexion { usuario: "alumno".into(), detalle: "x".into(), nombre: None };
        let adentro = EstadoDeSesion::Adentro { usuario: "alumno".into(), nombre: None };

        assert!(hay_que_retomar(&frenado, &en_marcha, &sin_conexion));
        assert!(!hay_que_retomar(&frenado, &en_marcha, &adentro));
        assert!(!hay_que_retomar(&en_marcha, &en_marcha, &sin_conexion));
        assert!(!hay_que_retomar(&en_marcha, &frenado, &sin_conexion));
    }

    #[test]
    fn espera_hasta_que_vence_el_freno() {
        let hora = |texto| DateTime::parse_from_rfc3339(texto).unwrap();
        let ahora = hora("2026-10-14T13:00:00.000Z");
        assert_eq!(espera_hasta(None, ahora), None);
        assert_eq!(espera_hasta(Some(hora("2026-10-14T13:05:00.000Z")), ahora), Some(Duration::from_secs(300)));
        assert_eq!(espera_hasta(Some(hora("2026-10-14T12:00:00.000Z")), ahora), Some(Duration::ZERO));
    }

    #[test]
    fn solo_acepta_un_miel_en_esta_misma_pc() {
        assert_eq!(origen_local("http://127.0.0.1:4010").as_deref(), Some("http://127.0.0.1:4010"));
        assert_eq!(origen_local("http://localhost:4010/principal/").as_deref(), Some("http://localhost:4010"));
        assert_eq!(origen_local("http://[::1]:4010").as_deref(), Some("http://[::1]:4010"));
        assert_eq!(origen_local("https://miel.unlam.edu.ar"), None);
        assert_eq!(origen_local("http://127.0.0.1.miel.unlam.edu.ar"), None);
        assert_eq!(origen_local("file://localhost/C:/x"), None);
        assert_eq!(origen_local("no es una dirección"), None);
    }
}
