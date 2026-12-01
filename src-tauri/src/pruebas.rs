//! El modo pruebas: con `npm run dev:rust`, Colmena (Rust) deja el modo espejo y entra al MIeL falso
//! (`scripts/fake-miel.mjs`) con su propia sesión, su freno y su base, en una carpeta de datos aparte.
//! Solo existe en desarrollo y solo acepta un MIeL en esta misma PC: hasta el cambio final, Colmena
//! (Rust) no le habla al MIeL real.

use std::error::Error;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Local};

use tauri::{AppHandle, Emitter, Url};

use crate::archivo_protegido::ArchivoProtegido;
use crate::avisos::Avisador;
use crate::base::{abrir_la_base, Base, ErrorDeBase, Reloj};
use crate::calendario::api::CalendarioDeGoogle;
use crate::calendario::en_la_app::{CalendarioDeLaApp, GoogleDeLaApp, IdEnLaCuenta};
use crate::calendario::google::{ClienteDeGoogle, DireccionesDeGoogle, PermisoDeGoogle};
use crate::calendario::http::HttpDeVerdad;
use crate::calendario::servicio::CalendarioDeLaCuenta;
use crate::calendario::sincronizar::CargaDelCalendario;
use crate::ciclo::{Ciclo, CorrerVuelta, EstadoDeLaSincronizacion, HistorialEnLaBase};
use crate::cliente::ClienteMiel;
use crate::credenciales::ArchivoDeCredenciales;
use crate::cuenta::{DatosDeLaCuenta, DatosEnLaBase};
use crate::entregas::en_la_app::{AlrededorEnLaApp, EntregasDeLaApp, PaginasDeLaApp};
use crate::entregas::pendientes::EntregasPendientes;
use crate::entregas::simulacion::Simulacion;
use crate::entregas::Entregas;
use crate::escritorio;
use crate::freno::{EstadoDelFreno, Freno};
use crate::guardado::Guardado;
use crate::horarios::Horarios;
use crate::material::bajada::{AlrededorDeLaBajada, BajadaDelMaterial};
use crate::material::bajador::Bajador;
use crate::material::abrir::{AbridorDelMaterial, Escritorio};
use crate::material::en_la_app::{
    AbridorDeLaApp, AlrededorDeLaAperturaEnLaApp, BajadaDeLaApp, EscritorioDeWindows, PaginasDelMaterialDeLaApp,
};
use crate::material::pantalla::PantallaDelMaterial;
use crate::material::textos::TextosDelMaterial;
use crate::material::Archivos;
use crate::panel::{self, iso};
use crate::recordatorios::Recordatorios;
use crate::registro::RegistroEnLaBase;
use crate::servicio_de_sesion::{EstadoDeSesion, PaginasDeLaSesion, ServicioDeSesion};
use crate::sesion::SesionMiel;
use crate::sesion_frenada::SesionFrenada;
use crate::vuelta::{azar, ErrorDeVuelta, Esperar, Vuelta};

/// La variable con la dirección del MIeL falso, que pone `scripts/dev-rust.mjs`.
const VARIABLE: &str = "COLMENA_MIEL";

/// Las variables del Google falso y su cliente de prueba, que pone `scripts/dev-rust.mjs`.
const VARIABLES_DE_GOOGLE: [&str; 3] = ["COLMENA_GOOGLE", "COLMENA_GOOGLE_CLIENTE", "COLMENA_GOOGLE_SECRETO"];

/// Donde se borra a mano un calendario que quedó en Google. En el modo pruebas, lo cargado en el Google falso.
const PAGINA_DE_GOOGLE: &str = "https://calendar.google.com/calendar/r/settings";

/// El idioma de la interfaz como lo informa Chrome en Windows en español de Argentina. En el cambio
/// final hay que leerlo de Windows, como `app.getLocale()`.
const IDIOMA: &str = "es-419";

/// Lo más que espera "Salir" a que termine la vuelta en curso y se guarde lo pendiente, como `QUIT_TIMEOUT_MS`:
/// salir nunca queda colgado.
const ESPERA_AL_SALIR: Duration = Duration::from_secs(10);

/// Lo más que espera "Salir" a que termine de subir una entrega que sigue avanzando (`UPLOAD_QUIT_MAX_MS`).
const ESPERA_A_LA_ENTREGA_AL_SALIR: Duration = Duration::from_secs(5 * 60);

/// Lo más que espera "Salir" a que termine de desconectarse Google Calendar de la cuenta que cerró sesión. Cada pedido
/// a Google tiene su propio límite; esto es para no quedar colgado si se suman varios.
const ESPERA_A_GOOGLE_AL_SALIR: Duration = Duration::from_secs(60);

/// Las desconexiones de Google Calendar que siguen en camino: borrar los datos de la cuenta no puede esperarlas, pero
/// "Salir" sí. Si la app se cerrara antes, Google seguiría conectado y la próxima cuenta cargaría sus entregas en el
/// calendario de la anterior.
#[derive(Clone, Default)]
struct Desconexiones(Arc<Mutex<Vec<tauri::async_runtime::JoinHandle<()>>>>);

impl Desconexiones {
    fn anotar(&self, desconexion: tauri::async_runtime::JoinHandle<()>) {
        self.0.lock().unwrap().push(desconexion);
    }

    /// Espera las que siguen en camino, hasta `tope`. `false` si no terminaron a tiempo.
    async fn esperar(&self, tope: Duration) -> bool {
        let pendientes = std::mem::take(&mut *self.0.lock().unwrap());
        let todas = async {
            for desconexion in pendientes {
                let _ = desconexion.await;
            }
        };
        tokio::time::timeout(tope, todas).await.is_ok()
    }
}

/// La carpeta del material bajado, dentro de los datos.
const MATERIAL: &str = "material";

/// El texto de los PDF del material, para la búsqueda: aparte, para no mezclarlo con el material.
const TEXTOS_DEL_MATERIAL: &str = "material-texto";

/// Cada cuánto se mira si la PC volvió de estar suspendida.
const REVISAR_LA_SUSPENSION: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct Pruebas {
    pub servicio: Arc<ServicioDeSesion<SesionMiel>>,
    pub ciclo: Arc<Ciclo>,
    pub freno: Arc<Mutex<Freno>>,
    pub base: Arc<Mutex<Base>>,
    pub recordatorios: Arc<Recordatorios>,
    pub entregas: Arc<EntregasDeLaApp>,
    pub simulacion: Arc<Simulacion>,
    pub pantalla_del_material: Arc<PantallaDelMaterial>,
    pub bajada_del_material: Arc<BajadaDeLaApp>,
    pub abridor_del_material: Arc<AbridorDeLaApp>,
    pub textos_del_material: Arc<TextosDelMaterial>,
    pub calendario: Arc<CalendarioDeLaApp>,
    desconexiones: Desconexiones,
    /// El origen del MIeL falso: "Ver en MIeL" abre sus páginas.
    pub miel: String,
    /// Lo que abre "Abrir Google Calendar" en Cuenta.
    pub pagina_de_google: String,
}

/// La dirección del MIeL falso, si la app corre en desarrollo y la variable apunta a esta misma PC.
pub fn miel_falso() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    origen_local(&std::env::var(VARIABLE).ok()?)
}

/// Si se pidió copiar los datos de la Colmena de Electron de `npm run dev:fake` (`COLMENA_MUDAR=si`). Solo en desarrollo.
pub fn se_muda() -> bool {
    cfg!(debug_assertions) && std::env::var("COLMENA_MUDAR").is_ok_and(|valor| valor == "si")
}

/// El Google falso y su cliente de prueba. Como el MIeL falso, solo en desarrollo y solo en esta misma PC: sin él,
/// Google Calendar no está disponible.
fn google_falso() -> Option<(String, ClienteDeGoogle)> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let [origen, id, secreto] = VARIABLES_DE_GOOGLE.map(|variable| std::env::var(variable).ok());
    Some((origen_local(&origen?)?, ClienteDeGoogle { id: id?, secreto: secreto? }))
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
    // El material bajado y el calendario de Google son de la cuenta: se borran con ella. Se arman después.
    let material_de_la_cuenta: Arc<OnceLock<Arc<BajadaDeLaApp>>> = Arc::default();
    let calendario_de_la_cuenta: Arc<OnceLock<Arc<CalendarioDeLaApp>>> = Arc::default();
    let desconexiones = Desconexiones::default();
    let mut servicio = ServicioDeSesion::new(
        ClienteMiel::new(SesionFrenada::new(sesion, freno.clone()).con_registro(registro)),
        ArchivoDeCredenciales(ArchivoProtegido::new(carpeta.join("credenciales.bin"))),
        Box::new(DatosDeLaCuentaEnLaApp {
            datos: DatosEnLaBase(base.clone()),
            material: material_de_la_cuenta.clone(),
            calendario: calendario_de_la_cuenta.clone(),
            desconexiones: desconexiones.clone(),
        }),
        // Los dos MIeL, el de la carrera y el de ingreso, son el mismo MIeL falso.
        Box::new({
            let miel = miel.clone();
            move |_| miel.clone()
        }),
    );
    let freno_de_la_sesion = freno.clone();
    // El ciclo se arma después del servicio, porque sus vueltas usan la sesión.
    let ciclo_de_la_sesion: Arc<OnceLock<Arc<Ciclo>>> = Arc::default();
    let ciclo_para_el_servicio = ciclo_de_la_sesion.clone();
    let material_para_el_servicio = material_de_la_cuenta.clone();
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
                if let Some(material) = material_para_el_servicio.get().cloned() {
                    tauri::async_runtime::spawn(async move { material.detener().await });
                }
            }
            ParaElCiclo::Nada => {}
        }
    });
    let servicio = Arc::new(servicio);
    let avisador = armar_el_avisador(app, base.clone());
    let mut recordatorios = Recordatorios::new(base.clone(), Arc::new(chrono::Local::now));
    // Lo que la persona carga o cambia va enseguida a Google Calendar.
    let calendario_al_cambiar = calendario_de_la_cuenta.clone();
    recordatorios.al_cambiar(move || {
        if let Some(calendario) = calendario_al_cambiar.get().cloned() {
            tauri::async_runtime::spawn(async move { calendario.cargar().await });
        }
    });
    let recordatorios = Arc::new(recordatorios);
    let (calendario, pagina_de_google) = armar_el_calendario(app, carpeta, base.clone())?;
    let _ = calendario_de_la_cuenta.set(calendario.clone());
    // La bandeja se arma al final, pero el freno y el ciclo la actualizan desde antes.
    let bandeja: Arc<OnceLock<Arc<dyn Fn() + Send + Sync>>> = Arc::default();
    let pendientes = Arc::new(EntregasPendientes::new(base.clone(), Arc::new(chrono::Local::now)));
    let material = armar_la_bajada(app, carpeta, servicio.clone(), freno.clone(), base.clone(), avisador.clone(), ciclo_de_la_sesion.clone());
    let _ = material_de_la_cuenta.set(material.clone());
    let bajando = material.clone();
    let textos = Archivos::new(carpeta.join(TEXTOS_DEL_MATERIAL));
    let textos_del_material = Arc::new(TextosDelMaterial::new(base.clone(), textos.clone()));
    let pantalla_del_material = Arc::new(PantallaDelMaterial::new(base.clone(), Box::new(move || bajando.bajando()), textos));
    let alrededor_de_la_apertura = AlrededorDeLaAperturaEnLaApp { app: app.clone(), bajada: material.clone(), servicio: servicio.clone() };
    let abridor_del_material = Arc::new(AbridorDelMaterial::new(
        base.clone(),
        Archivos::new(carpeta.join(MATERIAL)),
        EscritorioDeWindows,
        alrededor_de_la_apertura,
        Arc::new(chrono::Local::now),
    ));
    let bajada_del_material = material.clone();
    let ciclo = armar_el_ciclo(app, servicio.clone(), freno.clone(), base.clone(), recordatorios.clone(), avisador.clone(), pendientes.clone(), material, calendario.clone(), bandeja.clone());
    // El modo simulación es de esta PC, no de la cuenta: va aparte, en la carpeta de datos.
    let simulacion = Arc::new(Simulacion::new(carpeta.join("simulacion.txt")));
    let alrededor = AlrededorEnLaApp {
        app: app.clone(),
        simulacion: simulacion.clone(),
        pendientes,
        guardado: Guardado::new(base.clone(), Arc::new(|| chrono::Local::now().fixed_offset())),
        recordatorios: recordatorios.clone(),
        avisador: avisador.clone(),
    };
    let entregas = Arc::new(Entregas::new(PaginasDeLaApp(servicio.clone()), alrededor, Arc::new(chrono::Local::now)));
    let _ = ciclo_de_la_sesion.set(ciclo.clone());

    let ventana = app.clone();
    let servicio_del_freno = servicio.clone();
    let (avisador_del_freno, bandeja_del_freno) = (avisador.clone(), bandeja.clone());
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
        if let Some((motivo, desde)) = aviso_del_freno(&anterior, estado) {
            if let Err(err) = avisador_del_freno.freno_activado(motivo, desde) {
                eprintln!("No se pudo avisar que saltó el freno: {err}");
            }
        }
        *anterior = estado.clone();
        // El freno está tomado mientras avisa: la bandeja, que lo consulta, se actualiza aparte.
        if let Some(actualizar) = bandeja_del_freno.get().cloned() {
            std::thread::spawn(move || actualizar());
        }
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

    let pruebas = Pruebas {
        servicio,
        ciclo,
        freno,
        base,
        recordatorios,
        entregas,
        simulacion,
        pantalla_del_material,
        bajada_del_material,
        abridor_del_material,
        textos_del_material,
        calendario: calendario.clone(),
        desconexiones,
        miel,
        pagina_de_google,
    };
    // Al abrir la app sigue como quedó: si quedó conectada, carga enseguida.
    if calendario.empezar() {
        tauri::async_runtime::spawn(async move { calendario.cargar().await });
    }
    let _ = bandeja.set(escritorio::armar_la_bandeja(app, pruebas.clone())?);

    // Los avisos de entregas cercanas no dependen de MIeL: salen aunque la sincronización esté en pausa.
    let avisador_por_minuto = avisador.clone();
    std::thread::spawn(move || loop {
        if let Err(err) = avisador_por_minuto.cada_minuto() {
            eprintln!("No se pudieron revisar las entregas cercanas: {err}");
        }
        std::thread::sleep(Duration::from_secs(60));
    });

    // Al volver de una suspensión se recalcula la próxima vuelta y se revisan las entregas cercanas enseguida,
    // como `powerMonitor.on('resume')`. Se nota porque el reloj avanzó mucho más de lo que se durmió.
    let (ciclo_al_volver, avisador_al_volver) = (pruebas.ciclo.clone(), avisador.clone());
    std::thread::spawn(move || {
        let mut antes = chrono::Local::now();
        loop {
            std::thread::sleep(REVISAR_LA_SUSPENSION);
            let ahora = chrono::Local::now();
            if volvio_de_una_suspension(antes, ahora) {
                ciclo_al_volver.refrescar();
                if let Err(err) = avisador_al_volver.cada_minuto() {
                    eprintln!("No se pudieron revisar las entregas cercanas: {err}");
                }
            }
            antes = ahora;
        }
    });

    let servicio_al_abrir = pruebas.servicio.clone();
    tauri::async_runtime::spawn(async move { servicio_al_abrir.retomar().await });
    Ok(pruebas)
}

impl Pruebas {
    /// Anota que se escondió la ventana o se salió de la app (`recordClose`): desde ahí cuenta "mientras no
    /// estabas" en el panel.
    pub fn anotar_el_cierre(&self) {
        if let Err(err) = anotar_el_cierre(&self.base, chrono::Local::now().fixed_offset()) {
            eprintln!("No se pudo anotar el cierre de la ventana: {err}");
        }
    }

    /// Antes de salir, como `before-quit`: espera la entrega que esté subiendo, frena la sincronización y espera
    /// la vuelta en curso, guarda los pedidos que el registro juntó en memoria y, si la ventana estaba a la vista,
    /// anota el cierre. Con la ventana escondida queda el momento en que se escondió: lo de después no se vio.
    pub async fn al_salir(&self, ventana_a_la_vista: bool) {
        // Una entrega en camino se espera entera antes de cerrar nada: cortarla deja un archivo a medio subir. Si
        // MIeL no responde tiene su propio límite, y si avanza muy despacio, este tope.
        if tokio::time::timeout(ESPERA_A_LA_ENTREGA_AL_SALIR, self.entregas.al_cerrar()).await.is_err() {
            eprintln!("La entrega en camino tardó demasiado: se sale igual.");
        }
        if !self.desconexiones.esperar(ESPERA_A_GOOGLE_AL_SALIR).await {
            eprintln!("Desconectar Google Calendar tardó demasiado: se sale igual.");
        }
        let ordenar = async {
            self.ciclo.detener().await;
            self.servicio.con_el_cliente(async |cliente| cliente.sesion().guardar_el_registro()).await;
            if ventana_a_la_vista {
                self.anotar_el_cierre();
            }
        };
        if tokio::time::timeout(ESPERA_AL_SALIR, ordenar).await.is_err() {
            eprintln!("Cerrar tardó demasiado: se sale igual.");
        }
    }
}

/// Los datos de la cuenta con lo que va con ellos, como `beforeWipe`: antes de borrarlos (al cerrar sesión, o al entrar
/// con otro usuario) se corta la bajada y se borra el material de la PC, y se desconecta Google Calendar, que borra el
/// calendario "Colmena" de Google: si no, el de la cuenta anterior sigue avisando.
struct DatosDeLaCuentaEnLaApp {
    datos: DatosEnLaBase,
    material: Arc<OnceLock<Arc<BajadaDeLaApp>>>,
    calendario: Arc<OnceLock<Arc<CalendarioDeLaApp>>>,
    desconexiones: Desconexiones,
}

impl DatosDeLaCuentaEnLaApp {
    fn antes_de_borrar(&self) {
        if let Some(material) = self.material.get() {
            // No se puede esperar a que termine el archivo en camino: se corta y lo que llegue ya no se guarda.
            material.cortar();
            material.borrar_lo_bajado();
        }
        // El id del calendario está junto al permiso, no en la base: se puede borrar de Google después. "Salir" espera
        // a que termine.
        if let Some(calendario) = self.calendario.get().cloned() {
            let desconexion = tauri::async_runtime::spawn(async move { calendario.desconectar().await });
            self.desconexiones.anotar(desconexion);
        }
    }
}

impl DatosDeLaCuenta for DatosDeLaCuentaEnLaApp {
    fn reclamar(&self, usuario: &str) -> Result<(), ErrorDeBase> {
        if self.datos.es_de_otra_cuenta(usuario)? {
            self.antes_de_borrar();
        }
        self.datos.reclamar(usuario)
    }

    fn borrar(&self) -> Result<(), ErrorDeBase> {
        self.antes_de_borrar();
        self.datos.borrar()
    }

    fn nombre(&self) -> Option<String> {
        self.datos.nombre()
    }
}

fn anotar_el_cierre(base: &Mutex<Base>, ahora: DateTime<FixedOffset>) -> Result<(), ErrorDeBase> {
    let consulta = "INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)";
    base.lock().unwrap().escribir(|tx| tx.execute(consulta, [panel::CERRADA_EL, &iso(ahora)]))?;
    Ok(())
}

/// La PC estuvo suspendida si entre dos miradas pasó bastante más de lo que se durmió.
fn volvio_de_una_suspension(antes: DateTime<Local>, ahora: DateTime<Local>) -> bool {
    (ahora - antes).to_std().is_ok_and(|paso| paso > REVISAR_LA_SUSPENSION + Duration::from_secs(60))
}

/// El avisador muestra cada aviso en la app y en Windows, y avisa a la ventana que cambió el historial.
fn armar_el_avisador(app: &AppHandle, base: Arc<Mutex<Base>>) -> Arc<Avisador> {
    let ventana = app.clone();
    let mut avisador = Avisador::new(base, Box::new(move |aviso| escritorio::mostrar_el_aviso(&ventana, &aviso)), Arc::new(chrono::Local::now));
    let ventana = app.clone();
    avisador.al_cambiar(move || {
        let _ = ventana.emit("notifications:changed", ());
    });
    Arc::new(avisador)
}

/// Google Calendar, como `CalendarService` en `index.ts`: contra el Google falso, con la cuenta en `google.bin` y el
/// calendario en la zona horaria de la PC. Sin el Google falso queda "no disponible". Devuelve también lo que abre
/// "Abrir Google Calendar".
fn armar_el_calendario(app: &AppHandle, carpeta: &Path, base: Arc<Mutex<Base>>) -> Result<(Arc<CalendarioDeLaApp>, String), Box<dyn Error>> {
    let falso = google_falso();
    let pagina = falso.as_ref().map_or_else(|| PAGINA_DE_GOOGLE.to_string(), |(origen, _)| format!("{origen}/__pruebas/calendario"));
    let direcciones = falso.as_ref().map_or_else(DireccionesDeGoogle::de_google, |(origen, _)| DireccionesDeGoogle::falso(origen));
    // Sin cliente, el permiso no se usa: el calendario queda "no disponible" y nunca pide nada.
    let cliente = falso.as_ref().map_or_else(|| ClienteDeGoogle { id: String::new(), secreto: String::new() }, |(_, cliente)| cliente.clone());
    let http = Arc::new(HttpDeVerdad::new()?);
    let almacen = Box::new(ArchivoProtegido::new(carpeta.join("google.bin")));
    let permiso = Arc::new(PermisoDeGoogle::new(direcciones, cliente, almacen, http.clone(), Arc::new(chrono::Local::now)));
    let zona = iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into());
    let api = CalendarioDeGoogle::new(http, permiso.clone());
    let carga = CargaDelCalendario::new(base, api, Box::new(IdEnLaCuenta(permiso.clone())), zona);
    let abrir: Box<dyn Fn(&str) + Send + Sync> = if falso.is_some() {
        // El Google falso autoriza solo: Colmena sigue la dirección como lo haría el navegador, que vuelve enseguida a
        // la PC con el código. Así se prueba sin depender del navegador de la PC ni abrirle pestañas.
        Box::new(|url| {
            let url = url.to_string();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = seguir_como_el_navegador(&url).await {
                    eprintln!("No se pudo autorizar en el Google falso: {err}");
                }
            });
        })
    } else {
        Box::new(|url| {
            if let Err(err) = EscritorioDeWindows.abrir_en_el_navegador(url) {
                eprintln!("No se pudo abrir el navegador para conectar Google: {err}");
            }
        })
    };
    let google = falso.is_some().then(|| GoogleDeLaApp { permiso, abrir });
    let calendario = Arc::new(CalendarioDeLaCuenta::new(google, carga, Arc::new(chrono::Local::now)));
    let ventana = app.clone();
    calendario.al_cambiar(move |estado| {
        let _ = ventana.emit("calendar:changed", estado);
    });
    Ok((calendario, pagina))
}

/// Hace de navegador con el Google falso: pide la dirección para autorizar y sigue la vuelta a la PC.
async fn seguir_como_el_navegador(url: &str) -> wreq::Result<()> {
    let navegador = wreq::Client::builder().redirect(wreq::redirect::Policy::limited(3)).timeout(Duration::from_secs(30)).build()?;
    navegador.get(url).send().await?;
    Ok(())
}

/// La bajada del material, como `MaterialSync` en `index.ts`: baja por la sesión de la app, a la carpeta `material`
/// de los datos, y cuenta para el freno.
fn armar_la_bajada(
    app: &AppHandle,
    carpeta: &Path,
    servicio: Arc<ServicioDeSesion<SesionMiel>>,
    freno: Arc<Mutex<Freno>>,
    base: Arc<Mutex<Base>>,
    avisador: Arc<Avisador>,
    ciclo: Arc<OnceLock<Arc<Ciclo>>>,
) -> Arc<BajadaDeLaApp> {
    let archivos = Archivos::new(carpeta.join(MATERIAL));
    let textos = Archivos::new(carpeta.join(TEXTOS_DEL_MATERIAL));
    let bajador = Bajador::new(base, PaginasDelMaterialDeLaApp(servicio), archivos, textos, Arc::new(chrono::Local::now));
    let (freno_del_dia, freno_de_la_vuelta) = (freno.clone(), freno);
    let ventana = app.clone();
    let alrededor = AlrededorDeLaBajada {
        vuelta_corriendo: Box::new(move || ciclo.get().is_some_and(|c| matches!(c.estado(), EstadoDeLaSincronizacion::Corriendo { .. }))),
        pedidos_de_hoy: Box::new(move || freno_del_dia.lock().unwrap().pedidos_de_hoy()),
        lugar_en_la_vuelta: Box::new(move || freno_de_la_vuelta.lock().unwrap().lugar_en_la_vuelta()),
        al_cambiar: Box::new(move || {
            let _ = ventana.emit("material:changed", ());
        }),
        al_cargar: Box::new(move |comisiones| {
            if let Err(err) = avisador.material_cargado(&comisiones) {
                eprintln!("No se pudo avisar que se cargó el material: {err}");
            }
        }),
        esperar: Box::new(|espera| Box::pin(tokio::time::sleep(espera))),
        azar: Mutex::new(azar()),
    };
    Arc::new(BajadaDelMaterial::new(bajador, alrededor))
}

/// El ciclo de vueltas del modo pruebas: sincroniza solo, en sus horarios, contra el MIeL falso.
fn armar_el_ciclo(
    app: &AppHandle,
    servicio: Arc<ServicioDeSesion<SesionMiel>>,
    freno: Arc<Mutex<Freno>>,
    base: Arc<Mutex<Base>>,
    recordatorios: Arc<Recordatorios>,
    avisador: Arc<Avisador>,
    pendientes: Arc<EntregasPendientes>,
    material: Arc<BajadaDeLaApp>,
    calendario: Arc<CalendarioDeLaApp>,
    bandeja: Arc<OnceLock<Arc<dyn Fn() + Send + Sync>>>,
) -> Arc<Ciclo> {
    let reloj: Reloj = Arc::new(|| chrono::Local::now().fixed_offset());
    let esperar: Esperar = Box::new(|espera| Box::pin(tokio::time::sleep(espera)));
    let mut vuelta = Vuelta::new(Guardado::new(base.clone(), reloj.clone()), reloj, esperar, azar());
    let a_buscar = pendientes.clone();
    vuelta.con_practicas_a_leer(move || {
        a_buscar.comisiones().unwrap_or_else(|err| {
            eprintln!("No se pudieron leer las entregas sin confirmar: {err}");
            vec![]
        })
    });
    let vuelta = Arc::new(tokio::sync::Mutex::new(vuelta));
    let ventana = app.clone();
    let correr: CorrerVuelta = Box::new(move |cortar| {
        let (vuelta, servicio, freno, ventana) = (vuelta.clone(), servicio.clone(), freno.clone(), ventana.clone());
        let (recordatorios, avisador, pendientes, material) = (recordatorios.clone(), avisador.clone(), pendientes.clone(), material.clone());
        let calendario = calendario.clone();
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
            // Lo nuevo del material va dentro de la vuelta: cuenta para sus límites.
            if !cortar.is_cancelled() {
                material.bajar_lo_nuevo(&cortar).await;
            }
            freno.lock().unwrap().terminar_vuelta();
            servicio.con_el_cliente(async |cliente| cliente.sesion().guardar_el_registro()).await;
            // También si falló alguna sección: lo que sí se leyó ya está guardado y puede traer plazos.
            if !cortar.is_cancelled() {
                if let Err(err) = recordatorios.refrescar() {
                    eprintln!("No se pudieron revisar los plazos: {err}");
                }
                servicio.refrescar_nombre();
                for aviso in ["panel:changed", "materias:changed", "material:changed", "notifications:changed"] {
                    let _ = ventana.emit(aviso, ());
                }
                // La primera bajada de cada materia corre aparte, después de la vuelta: no se la espera.
                drop(material.despues_de_la_vuelta());
                if let Err(err) = avisador.despues_de_la_vuelta() {
                    eprintln!("No se pudieron revisar las novedades: {err}");
                }
                // No se espera: Google no tiene que demorar la vuelta, y un error queda en Cuenta.
                tauri::async_runtime::spawn(async move { calendario.cargar().await });
                // Las entregas que no se pudieron confirmar y ya figuran en el historial guardado.
                match pendientes.comprobar() {
                    Ok(registradas) => {
                        for entrega in registradas {
                            if let Err(err) = avisador.entrega_registrada(&entrega) {
                                eprintln!("No se pudo avisar que se registró una entrega: {err}");
                            }
                        }
                    }
                    Err(err) => eprintln!("No se pudieron revisar las entregas sin confirmar: {err}"),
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
        if let Some(actualizar) = bandeja.get() {
            actualizar();
        }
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

/// El motivo y desde cuándo, si el freno acaba de saltar: se avisa al pasar a detenido, no en cada cambio
/// mientras sigue detenido.
fn aviso_del_freno<'a>(anterior: &EstadoDelFreno, estado: &'a EstadoDelFreno) -> Option<(&'a str, &'a str)> {
    match (anterior, estado) {
        (EstadoDelFreno::Frenado { .. }, _) => None,
        (_, EstadoDelFreno::Frenado { motivo, desde, .. }) => Some((motivo, desde)),
        _ => None,
    }
}

/// Cuánto falta para que venza el freno: cero si ya venció, `None` si no vence solo.
fn espera_hasta(vence: Option<DateTime<FixedOffset>>, ahora: DateTime<FixedOffset>) -> Option<Duration> {
    vence.map(|vence| (vence - ahora).to_std().unwrap_or(Duration::ZERO))
}

#[cfg(test)]
mod datos_de_la_cuenta;

#[cfg(test)]
mod tests {
    use super::*;

    fn tarea(dura: Duration, termino: &Arc<Mutex<bool>>) -> tauri::async_runtime::JoinHandle<()> {
        let termino = termino.clone();
        tauri::async_runtime::JoinHandle::Tokio(tokio::spawn(async move {
            tokio::time::sleep(dura).await;
            *termino.lock().unwrap() = true;
        }))
    }

    #[tokio::test(start_paused = true)]
    async fn salir_espera_las_desconexiones_de_google_en_camino_y_las_corta_al_tope() {
        let desconexiones = Desconexiones::default();
        assert!(desconexiones.esperar(ESPERA_A_GOOGLE_AL_SALIR).await, "sin ninguna, no espera");

        let (primera, segunda) = (Arc::new(Mutex::new(false)), Arc::new(Mutex::new(false)));
        desconexiones.anotar(tarea(Duration::from_secs(5), &primera));
        desconexiones.anotar(tarea(Duration::from_secs(20), &segunda));
        assert!(desconexiones.esperar(ESPERA_A_GOOGLE_AL_SALIR).await);
        assert!(*primera.lock().unwrap() && *segunda.lock().unwrap());

        let colgada = Arc::new(Mutex::new(false));
        desconexiones.anotar(tarea(ESPERA_A_GOOGLE_AL_SALIR * 2, &colgada));
        assert!(!desconexiones.esperar(ESPERA_A_GOOGLE_AL_SALIR).await);
        assert!(!*colgada.lock().unwrap());
    }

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
    fn avisa_que_salto_el_freno_solo_al_pasar_a_detenido() {
        let frenado = |motivo: &str| EstadoDelFreno::Frenado { motivo: motivo.into(), desde: "2026-10-14T13:00:00.000Z".into(), hasta: None };
        let esperando = EstadoDelFreno::Esperando { motivo: "Errores.".into(), hasta: "2026-10-14T13:05:00.000Z".into() };
        let en_marcha = EstadoDelFreno::EnMarcha;

        assert_eq!(aviso_del_freno(&en_marcha, &frenado("503")), Some(("503", "2026-10-14T13:00:00.000Z")));
        assert_eq!(aviso_del_freno(&esperando, &frenado("5 errores")), Some(("5 errores", "2026-10-14T13:00:00.000Z")));
        assert_eq!(aviso_del_freno(&frenado("503"), &frenado("Lo detuviste")), None);
        assert_eq!(aviso_del_freno(&en_marcha, &esperando), None);
        assert_eq!(aviso_del_freno(&frenado("503"), &en_marcha), None);
    }

    #[test]
    fn anota_el_cierre_donde_lo_lee_el_panel() {
        let carpeta = std::env::temp_dir().join(format!("colmena-cierre-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&carpeta);
        let reloj = Arc::new(|| DateTime::parse_from_rfc3339("2026-10-14T12:00:00.000Z").unwrap());
        let base = Mutex::new(Base::abrir(carpeta.join("datos.db"), crate::cifrado::clave_nueva(), reloj).unwrap());

        anotar_el_cierre(&base, DateTime::parse_from_rfc3339("2026-10-14T10:30:00-03:00").unwrap()).unwrap();

        let cerrada_el = crate::espejo::ajuste(base.lock().unwrap().conexion(), panel::CERRADA_EL).unwrap();
        assert_eq!(cerrada_el.as_deref(), Some("2026-10-14T13:30:00.000Z"));
        let _ = std::fs::remove_dir_all(&carpeta);
    }

    #[test]
    fn nota_que_volvio_de_una_suspension_si_el_reloj_salto_mucho_mas_de_lo_que_se_durmio() {
        let a_las = |texto| DateTime::parse_from_rfc3339(texto).unwrap().with_timezone(&Local);
        let antes = a_las("2026-10-14T10:00:00-03:00");
        assert!(!volvio_de_una_suspension(antes, a_las("2026-10-14T10:00:10-03:00")));
        assert!(!volvio_de_una_suspension(antes, a_las("2026-10-14T10:00:40-03:00")));
        assert!(volvio_de_una_suspension(antes, a_las("2026-10-14T10:01:30-03:00")));
        assert!(volvio_de_una_suspension(antes, a_las("2026-10-14T18:00:00-03:00")));
        // Si el reloj se atrasa, no.
        assert!(!volvio_de_una_suspension(antes, a_las("2026-10-14T09:00:00-03:00")));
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
