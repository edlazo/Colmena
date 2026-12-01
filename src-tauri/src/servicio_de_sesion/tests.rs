//! Los casos de `tests/auth-service.test.ts`, con un MIeL de mentira como `FakeMiel` de `tests/fakes.ts`.

use std::sync::Arc;

use chrono::{Local, TimeZone};

use super::*;
use crate::archivo_protegido::{de_prueba, ArchivoProtegido};
use crate::freno::{AlmacenDelFreno, DatosDelFreno, EstadoDelFreno, Freno};
use crate::sesion::{ErrorDeMiel, Metodo, Pedido, Respuesta};
use crate::sesion_frenada::{Canal, SesionFrenada};

/// Lo que recuerda el MIeL de mentira; el test lo mira y lo cambia mientras el servicio lo usa.
struct EstadoFalso {
    pedidos: Vec<String>,
    validas: (String, String),
    bloqueado: String,
    caido: bool,
    /// Estado con el que responden las páginas; distinto de 200 simula a MIeL en mantenimiento.
    estado_de_las_paginas: u16,
    guardadas: u32,
    origenes: Vec<String>,
    cookie: bool,
    adentro: bool,
    pagina: Option<String>,
    /// Los archivos del material no terminan de bajar.
    lento: bool,
}

#[derive(Clone)]
struct MielFalso(Arc<Mutex<EstadoFalso>>);

impl MielFalso {
    fn new() -> MielFalso {
        MielFalso(Arc::new(Mutex::new(EstadoFalso {
            pedidos: vec![],
            validas: ("alumno".into(), "correcta".into()),
            bloqueado: "bloqueado".into(),
            caido: false,
            estado_de_las_paginas: 200,
            guardadas: 0,
            origenes: vec![],
            cookie: false,
            adentro: false,
            pagina: None,
            lento: false,
        })))
    }

    fn con<T>(&self, f: impl FnOnce(&mut EstadoFalso) -> T) -> T {
        f(&mut self.0.lock().unwrap())
    }

    /// Los pedidos, como "MÉTODO ruta" sin el `?_=hora` que agrega el sitio.
    fn pedidos(&self) -> Vec<String> {
        self.con(|m| m.pedidos.clone())
    }

    fn ingresos(&self) -> usize {
        self.pedidos().iter().filter(|p| p.starts_with("POST /principal/event/login/")).count()
    }

    /// La app se cerró y se volvió a abrir: quedan las cookies, no hay ninguna página abierta.
    fn reabrir_la_app(&self) {
        self.con(|m| {
            m.pagina = None;
            m.pedidos.clear();
        });
    }

    /// La sesión de MIeL venció.
    fn vencer(&self) {
        self.con(|m| m.adentro = false);
    }
}

impl Canal for MielFalso {
    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel> {
        // Como la red: el pedido nunca vuelve en el acto.
        tokio::task::yield_now().await;
        if pedido.bajada {
            let lento = self.con(|m| {
                m.pedidos.push(format!("GET {}", pedido.ruta));
                m.lento
            });
            if lento {
                std::future::pending::<()>().await;
            }
            return Ok(Respuesta { estado: 200, cuerpo: String::new(), bytes: Some(b"archivo".to_vec()) });
        }
        let mut m = self.0.lock().unwrap();
        let ruta = pedido.ruta.split('?').next().unwrap().to_string();
        let metodo = if pedido.metodo == Metodo::Post { "POST" } else { "GET" };
        m.pedidos.push(format!("{metodo} {ruta}"));
        if m.caido {
            return Err(ErrorDeMiel::Red);
        }
        m.cookie = true;
        let respuesta = |estado: u16, cuerpo: &str| Ok(Respuesta { estado, cuerpo: cuerpo.into(), bytes: None });
        if pedido.ajax.is_none() {
            if m.estado_de_las_paginas != 200 {
                return respuesta(m.estado_de_las_paginas, "");
            }
            m.pagina = Some(ruta.clone());
        }
        if ruta == "/principal/event/isLogged/" {
            return respuesta(200, if m.adentro { "1" } else { "0" });
        }
        if ruta == "/principal/event/login/" {
            let campos = pedido.formulario.clone().unwrap_or_default();
            let campo = |nombre: &str| campos.iter().find(|(c, _)| c == nombre).map(|(_, v)| v.clone()).unwrap_or_default();
            if campo("usuario") == m.bloqueado {
                return respuesta(200, r#"{"estado":3}"#);
            }
            if (campo("usuario"), campo("clave")) == m.validas {
                m.adentro = true;
                return respuesta(200, r#"{"estado":0}"#);
            }
            return respuesta(200, r#"{"estado":1}"#);
        }
        respuesta(200, "<html></html>")
    }

    fn hay_pagina_abierta(&self) -> bool {
        self.con(|m| m.pagina.is_some())
    }
}

impl SesionDeMiel for MielFalso {
    fn tiene_cookies(&self) -> bool {
        self.con(|m| m.cookie)
    }

    fn guardar(&self) -> io::Result<()> {
        self.con(|m| m.guardadas += 1);
        Ok(())
    }

    fn borrar(&mut self) -> io::Result<()> {
        self.con(|m| {
            m.cookie = false;
            m.adentro = false;
            m.pagina = None;
        });
        Ok(())
    }

    fn cambiar_origen(&mut self, origen: &str) {
        self.con(|m| m.origenes.push(origen.to_string()));
    }
}

#[derive(Default)]
struct Cuenta {
    dueno: Option<String>,
    borradas: u32,
    falla_al_borrar: bool,
    nombre: Option<String>,
}

/// Los datos de la cuenta en memoria, como `MemoryAccountData`.
#[derive(Clone, Default)]
struct CuentaEnMemoria(Arc<Mutex<Cuenta>>);

impl CuentaEnMemoria {
    fn con<T>(&self, f: impl FnOnce(&mut Cuenta) -> T) -> T {
        f(&mut self.0.lock().unwrap())
    }
}

impl DatosDeLaCuenta for CuentaEnMemoria {
    fn reclamar(&self, usuario: &str) -> Result<(), ErrorDeBase> {
        self.con(|c| {
            if c.dueno.as_ref().is_some_and(|d| d.trim().to_lowercase() != usuario.trim().to_lowercase()) {
                c.borradas += 1;
            }
            c.dueno = Some(usuario.to_string());
        });
        Ok(())
    }

    fn borrar(&self) -> Result<(), ErrorDeBase> {
        self.con(|c| {
            if c.falla_al_borrar {
                return Err(ErrorDeBase::Io(io::Error::other("el archivo está en uso")));
            }
            c.dueno = None;
            c.nombre = None;
            c.borradas += 1;
            Ok(())
        })
    }

    fn nombre(&self) -> Option<String> {
        self.con(|c| c.nombre.clone())
    }
}

struct SinGuardar;

impl AlmacenDelFreno for SinGuardar {
    fn cargar(&self) -> Option<DatosDelFreno> {
        None
    }

    fn guardar(&self, _: &DatosDelFreno) -> io::Result<()> {
        Ok(())
    }
}

struct Prueba {
    miel: MielFalso,
    cuenta: CuentaEnMemoria,
    credenciales: ArchivoDeCredenciales,
    sitios: Arc<Mutex<Vec<Sitio>>>,
    estados: Arc<Mutex<Vec<EstadoDeSesion>>>,
    freno: Arc<Mutex<Freno>>,
    servicio: ServicioDeSesion<MielFalso>,
}

fn alumno(clave: &str, sitio: Sitio) -> Credenciales {
    Credenciales { usuario: "alumno".into(), clave: clave.into(), sitio }
}

fn prueba(nombre: &str, guardadas: Option<Credenciales>) -> Prueba {
    let miel = MielFalso::new();
    let cuenta = CuentaEnMemoria::default();
    let (protegido, ruta) = de_prueba(&format!("sesion-{nombre}"));
    let credenciales = ArchivoDeCredenciales(protegido);
    if let Some(guardadas) = &guardadas {
        credenciales.guardar(guardadas).unwrap();
    }
    let reloj = Box::new(|| Local.with_ymd_and_hms(2026, 10, 14, 10, 0, 0).unwrap());
    let freno = Arc::new(Mutex::new(Freno::abrir(Box::new(SinGuardar), reloj, Box::new(|_| {}))));
    let sitios = Arc::new(Mutex::new(vec![]));
    let anotados = sitios.clone();
    let origen_de: OrigenDe = Box::new(move |sitio| {
        anotados.lock().unwrap().push(sitio);
        format!("http://{sitio:?}.prueba").to_lowercase()
    });
    let cliente = ClienteMiel::new(SesionFrenada::new(miel.clone(), freno.clone()));
    let mut servicio = ServicioDeSesion::new(
        cliente,
        ArchivoDeCredenciales(ArchivoProtegido::new(ruta)),
        Box::new(cuenta.clone()),
        origen_de,
    );
    let estados = Arc::new(Mutex::new(vec![]));
    let avisados = estados.clone();
    servicio.al_cambiar(move |estado| avisados.lock().unwrap().push(estado.clone()));
    Prueba { miel, cuenta, credenciales, sitios, estados, freno, servicio }
}

impl Prueba {
    fn guardadas(&self) -> Option<Credenciales> {
        self.credenciales.cargar()
    }

    fn avisos(&self) -> Vec<&'static str> {
        self.estados.lock().unwrap().iter().map(nombre_del_estado).collect()
    }
}

fn nombre_del_estado(estado: &EstadoDeSesion) -> &'static str {
    match estado {
        EstadoDeSesion::Afuera { .. } => "signedOut",
        EstadoDeSesion::Entrando { .. } => "signingIn",
        EstadoDeSesion::Adentro { .. } => "signedIn",
        EstadoDeSesion::Rechazado { .. } => "rejected",
        EstadoDeSesion::Bloqueado { .. } => "blocked",
        EstadoDeSesion::SinConexion { .. } => "offline",
    }
}

fn adentro(nombre: Option<&str>) -> EstadoDeSesion {
    EstadoDeSesion::Adentro { usuario: "alumno".into(), nombre: nombre.map(str::to_string) }
}

fn sin_conexion(detalle: &str) -> EstadoDeSesion {
    EstadoDeSesion::SinConexion { usuario: "alumno".into(), detalle: detalle.into(), nombre: None }
}

async fn entrar(p: &Prueba) -> EstadoDeSesion {
    p.servicio.entrar("alumno".into(), "correcta".into(), Sitio::Miel).await
}

#[tokio::test]
async fn el_nombre_llega_despues_de_la_primera_vuelta_y_se_avisa_una_sola_vez() {
    let p = prueba("nombre", None);
    entrar(&p).await;

    p.cuenta.con(|c| c.nombre = Some("PRUEBA, ALUMNO".into()));
    p.servicio.refrescar_nombre();
    p.servicio.refrescar_nombre();

    assert_eq!(p.servicio.estado(), adentro(Some("PRUEBA, ALUMNO")));
    assert_eq!(p.avisos(), ["signingIn", "signedIn", "signedIn"]);
}

#[tokio::test]
async fn un_nombre_guardado_vacio_no_se_muestra_ni_se_vuelve_a_avisar() {
    let p = prueba("nombre-vacio", None);
    p.cuenta.con(|c| c.nombre = Some(String::new()));

    entrar(&p).await;
    p.servicio.refrescar_nombre();

    assert_eq!(p.servicio.estado(), adentro(None));
    assert_eq!(p.avisos(), ["signingIn", "signedIn"]);
}

#[tokio::test]
async fn entrar_al_de_ingreso_apunta_la_sesion_ahi_guarda_el_sitio_y_es_otra_cuenta() {
    let p = prueba("ingreso", None);
    entrar(&p).await;

    p.servicio.entrar("alumno".into(), "correcta".into(), Sitio::Ingreso).await;

    assert_eq!(*p.sitios.lock().unwrap(), [Sitio::Miel, Sitio::Ingreso]);
    assert_eq!(p.miel.con(|m| m.origenes.clone()), ["http://miel.prueba", "http://ingreso.prueba"]);
    assert_eq!(p.guardadas(), Some(alumno("correcta", Sitio::Ingreso)));
    // El mismo usuario en el otro MIeL: los datos de la carrera se borran antes de usar la base.
    assert_eq!(p.cuenta.con(|c| (c.dueno.clone(), c.borradas)), (Some("ingreso:alumno".into()), 1));
}

#[tokio::test]
async fn al_abrir_la_app_vuelve_al_miel_de_la_cuenta_guardada() {
    let p = prueba("vuelve-al-sitio", Some(alumno("correcta", Sitio::Ingreso)));

    assert_eq!(p.servicio.retomar().await, adentro(None));
    assert_eq!(*p.sitios.lock().unwrap(), [Sitio::Ingreso]);
    assert_eq!(p.cuenta.con(|c| c.dueno.clone()).as_deref(), Some("ingreso:alumno"));
}

#[tokio::test]
async fn entrar_guarda_las_credenciales_y_la_sesion_cuando_miel_acepta() {
    let p = prueba("acepta", None);

    assert_eq!(entrar(&p).await, adentro(None));
    assert_eq!(p.avisos(), ["signingIn", "signedIn"]);
    assert_eq!(p.guardadas(), Some(alumno("correcta", Sitio::Miel)));
    assert_eq!(p.miel.con(|m| m.guardadas), 1);
}

#[tokio::test]
async fn no_guarda_nada_cuando_miel_rechaza_y_hace_un_solo_intento() {
    let p = prueba("rechaza", None);

    let estado = p.servicio.entrar("alumno".into(), "incorrecta".into(), Sitio::Miel).await;

    assert_eq!(estado, EstadoDeSesion::Rechazado { usuario: "alumno".into(), manual: true });
    assert_eq!(p.guardadas(), None);
    assert_eq!(p.miel.ingresos(), 1);
}

#[tokio::test]
async fn informa_el_usuario_bloqueado() {
    let p = prueba("bloqueado", None);

    let estado = p.servicio.entrar("bloqueado".into(), "x".into(), Sitio::Miel).await;

    assert_eq!(estado, EstadoDeSesion::Bloqueado { usuario: "bloqueado".into() });
    assert_eq!(p.guardadas(), None);
}

#[tokio::test]
async fn vuelve_al_formulario_con_el_motivo_si_no_hay_conexion() {
    let p = prueba("sin-conexion", None);
    p.miel.con(|m| m.caido = true);

    assert_eq!(entrar(&p).await, EstadoDeSesion::Afuera { detalle: Some("No se pudo conectar con MIeL".into()) });
    assert_eq!(p.guardadas(), None);
}

#[tokio::test]
async fn si_la_portada_no_carga_no_envia_el_formulario() {
    let p = prueba("portada", None);
    p.miel.con(|m| m.estado_de_las_paginas = 503);

    assert_eq!(entrar(&p).await, EstadoDeSesion::Afuera { detalle: Some("La portada de MIeL respondió 503".into()) });
    assert_eq!(p.miel.ingresos(), 0);
    assert_eq!(p.guardadas(), None);
}

#[tokio::test]
async fn no_manda_dos_inicios_de_sesion_a_la_vez() {
    let p = prueba("a-la-vez", None);

    let (primero, segundo) = tokio::join!(entrar(&p), entrar(&p));

    assert_eq!(p.miel.ingresos(), 1);
    assert_eq!((primero, segundo), (adentro(None), adentro(None)));
}

#[tokio::test]
async fn sin_credenciales_guardadas_no_le_pide_nada_a_miel() {
    let p = prueba("sin-credenciales", None);

    assert_eq!(p.servicio.retomar().await, EstadoDeSesion::Afuera { detalle: None });
    assert!(p.miel.pedidos().is_empty());
}

#[tokio::test]
async fn al_reabrir_la_app_reutiliza_la_sesion_viva_sin_volver_a_entrar() {
    let p = prueba("sesion-viva", None);
    entrar(&p).await;
    p.miel.reabrir_la_app();

    assert_eq!(p.servicio.retomar().await, adentro(None));
    assert_eq!(p.miel.pedidos(), ["GET /", "GET /principal/event/isLogged/"]);
}

#[tokio::test]
async fn con_la_portada_ya_abierta_no_la_vuelve_a_cargar() {
    let p = prueba("portada-abierta", None);
    entrar(&p).await;
    p.miel.con(|m| m.pedidos.clear());

    p.servicio.retomar().await;

    assert_eq!(p.miel.pedidos(), ["GET /principal/event/isLogged/"]);
}

#[tokio::test]
async fn vuelve_a_entrar_una_sola_vez_cuando_la_sesion_vencio() {
    let p = prueba("vencida", None);
    entrar(&p).await;
    p.miel.vencer();
    p.miel.reabrir_la_app();

    assert_eq!(p.servicio.retomar().await, adentro(None));
    assert_eq!(p.miel.pedidos(), ["GET /", "GET /principal/event/isLogged/", "POST /principal/event/login/"]);
}

#[tokio::test]
async fn si_miel_rechaza_las_credenciales_guardadas_las_borra_y_no_reintenta_nunca() {
    let p = prueba("rechaza-guardadas", Some(alumno("vieja", Sitio::Miel)));

    assert_eq!(p.servicio.retomar().await, EstadoDeSesion::Rechazado { usuario: "alumno".into(), manual: false });
    assert_eq!(p.guardadas(), None);

    p.servicio.retomar().await;
    p.servicio.retomar().await;
    assert_eq!(p.miel.ingresos(), 1);
}

#[tokio::test]
async fn sin_conexion_conserva_las_credenciales_para_reintentar_despues() {
    let p = prueba("reintentar", Some(alumno("correcta", Sitio::Miel)));
    p.miel.con(|m| m.caido = true);

    assert_eq!(p.servicio.retomar().await, sin_conexion("No se pudo conectar con MIeL"));
    assert!(p.guardadas().is_some());

    p.miel.con(|m| m.caido = false);
    assert_eq!(p.servicio.retomar().await, adentro(None));
}

#[tokio::test]
async fn si_la_portada_no_carga_al_reabrir_no_consulta_ni_vuelve_a_entrar_y_conserva_las_credenciales() {
    let p = prueba("portada-al-reabrir", None);
    entrar(&p).await;
    p.miel.reabrir_la_app();
    // Un 500 y no un 503 como en Electron: acá el freno está en el medio, y un 503 lo activa.
    p.miel.con(|m| m.estado_de_las_paginas = 500);

    assert_eq!(p.servicio.retomar().await, sin_conexion("La portada de MIeL respondió 500"));
    assert_eq!(p.miel.pedidos(), ["GET /"]);
    assert!(p.guardadas().is_some());

    p.miel.con(|m| m.estado_de_las_paginas = 200);
    assert_eq!(p.servicio.retomar().await, adentro(None));
}

#[tokio::test]
async fn salir_borra_credenciales_sesion_y_datos_de_la_cuenta() {
    let p = prueba("salir", None);
    entrar(&p).await;

    assert_eq!(p.servicio.salir().await, EstadoDeSesion::Afuera { detalle: None });
    assert_eq!(p.guardadas(), None);
    assert!(!p.miel.tiene_cookies());
    assert_eq!(p.cuenta.con(|c| c.borradas), 1);
}

#[tokio::test]
async fn si_no_se_pueden_borrar_los_datos_la_sesion_queda_cerrada_igual_y_lo_avisa() {
    let p = prueba("salir-con-falla", None);
    entrar(&p).await;
    p.cuenta.con(|c| c.falla_al_borrar = true);

    let estado = p.servicio.salir().await;

    let detalle = "La sesión se cerró, pero no se pudo borrar todo de esta PC: Error interno: \
                   No se pudo guardar la base de datos: el archivo está en uso";
    assert_eq!(estado, EstadoDeSesion::Afuera { detalle: Some(detalle.into()) });
    assert_eq!(p.servicio.estado(), estado);
    assert_eq!(p.guardadas(), None);
}

#[tokio::test]
async fn los_datos_quedan_a_nombre_del_usuario_que_inicio_sesion() {
    let p = prueba("dueno", None);

    entrar(&p).await;

    assert_eq!(p.cuenta.con(|c| (c.dueno.clone(), c.borradas)), (Some("alumno".into()), 0));
}

#[tokio::test]
async fn la_misma_cuenta_escrita_con_otras_mayusculas_no_borra_los_datos() {
    let p = prueba("mayusculas", None);
    p.cuenta.con(|c| c.dueno = Some("ALUMNO".into()));

    entrar(&p).await;

    assert_eq!(p.cuenta.con(|c| c.borradas), 0);
}

#[tokio::test]
async fn los_datos_quedan_a_nombre_del_usuario_tambien_al_retomar_una_sesion_viva() {
    let p = prueba("dueno-al-retomar", None);
    entrar(&p).await;
    p.miel.reabrir_la_app();
    p.cuenta.con(|c| c.dueno = None);

    p.servicio.retomar().await;

    assert_eq!(p.miel.ingresos(), 0);
    assert_eq!(p.cuenta.con(|c| c.dueno.clone()).as_deref(), Some("alumno"));
}

#[tokio::test]
async fn los_datos_se_conservan_si_miel_rechaza_las_credenciales_guardadas() {
    let p = prueba("rechazo-conserva", None);
    entrar(&p).await;
    p.miel.con(|m| m.validas = ("alumno".into(), "nueva".into()));
    p.miel.vencer();
    p.miel.reabrir_la_app();

    assert!(matches!(p.servicio.retomar().await, EstadoDeSesion::Rechazado { .. }));
    assert_eq!(p.cuenta.con(|c| (c.dueno.clone(), c.borradas)), (Some("alumno".into()), 0));
}

#[tokio::test]
async fn los_datos_se_borran_cuando_despues_de_un_rechazo_entra_otra_cuenta() {
    let p = prueba("otra-cuenta", None);
    entrar(&p).await;
    p.miel.con(|m| m.validas = ("otra".into(), "clave".into()));
    p.miel.vencer();
    p.miel.reabrir_la_app();
    p.servicio.retomar().await;
    // Sería el tercer inicio de sesión de la hora: en la app, el rechazo activa el freno y la persona
    // toca "Reanudar" antes de entrar con otra cuenta.
    p.freno.lock().unwrap().reanudar();

    p.servicio.entrar("otra".into(), "clave".into(), Sitio::Miel).await;

    assert_eq!(p.cuenta.con(|c| (c.dueno.clone(), c.borradas)), (Some("otra".into()), 1));
}

#[test]
fn el_estado_le_llega_a_la_interfaz_como_auth_state() {
    let json = |estado: EstadoDeSesion| serde_json::to_value(estado).unwrap();
    assert_eq!(json(EstadoDeSesion::Afuera { detalle: None }), serde_json::json!({ "status": "signedOut" }));
    assert_eq!(json(adentro(Some("PRUEBA, ALUMNO"))), serde_json::json!({ "status": "signedIn", "usuario": "alumno", "nombre": "PRUEBA, ALUMNO" }));
    assert_eq!(
        json(EstadoDeSesion::Rechazado { usuario: "alumno".into(), manual: false }),
        serde_json::json!({ "status": "rejected", "usuario": "alumno", "manual": false })
    );
    assert_eq!(json(sin_conexion("x")), serde_json::json!({ "status": "offline", "usuario": "alumno", "detalle": "x" }));
}

const ARCHIVO: &str = "/contenido/event/descargarElemento/comision/1/a/a7.pdf/id/7";

/// Espera a que MIeL haya recibido `cuantas` bajadas.
async fn bajadas(miel: &MielFalso, cuantas: usize) {
    while miel.pedidos().iter().filter(|p| p.contains(ARCHIVO)).count() < cuantas {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn la_bajada_del_material_cede_el_cliente_a_una_entrega_y_vuelve_a_pedir_el_archivo() {
    let p = prueba("cede", None);
    p.miel.con(|m| m.lento = true);
    let cancelar = CancellationToken::new();
    let entrega = async {
        bajadas(&p.miel, 1).await;
        let prioridad = p.servicio.con_prioridad();
        // Con el archivo en camino, la entrega usa el cliente sin esperarlo, en todos sus pedidos.
        for _ in 0..2 {
            p.servicio.con_el_cliente(async |cliente| cliente.sesion_viva().await.unwrap()).await;
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
        assert_eq!(p.miel.pedidos().iter().filter(|x| x.contains(ARCHIVO)).count(), 1);
        p.miel.con(|m| m.lento = false);
        drop(prioridad);
    };

    let (bajado, ()) = tokio::join!(p.servicio.bajar(ARCHIVO, Clase::PrimeraBajada, &cancelar), entrega);

    assert_eq!(bajado.ok(), Some(b"archivo".to_vec()));
    assert_eq!(p.miel.pedidos().iter().filter(|x| x.contains(ARCHIVO)).count(), 2);
    assert_eq!(p.freno.lock().unwrap().estado(), EstadoDelFreno::EnMarcha);
}

#[tokio::test(start_paused = true)]
async fn un_corte_de_la_bajada_vale_tambien_mientras_espera_a_una_entrega() {
    let p = prueba("cede-corte", None);
    p.miel.con(|m| m.lento = true);
    let cancelar = CancellationToken::new();
    let cortar = async {
        bajadas(&p.miel, 1).await;
        let _prioridad = p.servicio.con_prioridad();
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        cancelar.cancel();
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    };

    let (bajado, ()) = tokio::join!(p.servicio.bajar(ARCHIVO, Clase::PrimeraBajada, &cancelar), cortar);

    assert!(matches!(bajado, Err(ErrorDeLectura::Pedido(ErrorDePedido::Cancelado))));
    assert_eq!(p.miel.pedidos().iter().filter(|x| x.contains(ARCHIVO)).count(), 1);
}

#[tokio::test(start_paused = true)]
async fn los_cortes_de_una_entrega_no_hacen_saltar_el_freno() {
    // Dentro de una vuelta no se vuelve a pedir; aparte, un número acotado de veces. Lo que queda va en la próxima.
    for (clase, pedidas) in [(Clase::Vuelta, 1), (Clase::PrimeraBajada, MAX_CESIONES as usize)] {
        let p = prueba("cede-tope", None);
        p.miel.con(|m| m.lento = true);
        p.freno.lock().unwrap().empezar_vuelta();
        let cancelar = CancellationToken::new();
        let entregas = async {
            for vez in 1.. {
                bajadas(&p.miel, vez).await;
                let _prioridad = p.servicio.con_prioridad();
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        };
        let resultado = tokio::select! {
            resultado = p.servicio.bajar(ARCHIVO, clase, &cancelar) => resultado,
            () = entregas => unreachable!(),
        };
        assert!(matches!(resultado, Err(ErrorDeLectura::Pedido(ErrorDePedido::Cancelado))));
        assert_eq!(p.miel.pedidos().iter().filter(|x| x.contains(ARCHIVO)).count(), pedidas);
        assert_eq!(p.freno.lock().unwrap().estado(), EstadoDelFreno::EnMarcha);
    }
}
