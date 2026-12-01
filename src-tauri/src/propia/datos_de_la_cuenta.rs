//! Lo que se borra con los datos de la cuenta.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::calendario::en_la_app::PermisoDeLaApp;
use crate::calendario::google::CuentaDeGoogle;
use crate::cifrado::clave_nueva;

/// Los datos de "alumno", con un archivo bajado y su texto, en una carpeta nueva.
fn datos(nombre: &str) -> (DatosDeLaCuentaEnLaApp, PathBuf) {
    let carpeta = std::env::temp_dir().join(format!("colmena-datos-con-material-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), Arc::new(|| chrono::Local::now().fixed_offset())).unwrap()));
    let protegido = |nombre: &str| ArchivoProtegido::new(carpeta.join(nombre));
    let freno = Freno::abrir(Box::new(protegido("freno.bin")), Box::new(chrono::Local::now), Box::new(|_| {}));
    let sesion = SesionMiel::new("http://127.0.0.1:9", "es-419", protegido("sesion.bin")).unwrap();
    let servicio = ServicioDeSesion::new(
        ClienteMiel::new(SesionFrenada::new(sesion, Arc::new(Mutex::new(freno)))),
        ArchivoDeCredenciales(protegido("credenciales.bin")),
        Box::new(DatosEnLaBase(base.clone())),
        Box::new(|_| "http://127.0.0.1:9".into()),
    );
    let (archivos, textos) = (Archivos::new(carpeta.join(MATERIAL)), Archivos::new(carpeta.join(TEXTOS_DEL_MATERIAL)));
    let paginas = PaginasDelMaterialDeLaApp(Arc::new(servicio));
    let bajador = Bajador::new(base.clone(), paginas, archivos, textos, Arc::new(chrono::Local::now));
    let alrededor = AlrededorDeLaBajada {
        vuelta_corriendo: Box::new(|| false),
        pedidos_de_hoy: Box::new(|| 0),
        lugar_en_la_vuelta: Box::new(|| 0),
        al_cambiar: Box::new(|| {}),
        al_cargar: Box::new(|_| {}),
        esperar: Box::new(|_| Box::pin(async {})),
        azar: Mutex::new(Box::new(|| 0.0)),
    };
    let material: Arc<OnceLock<Arc<BajadaDeLaApp>>> = Arc::default();
    let _ = material.set(Arc::new(BajadaDelMaterial::new(bajador, alrededor)));
    let datos = DatosDeLaCuentaEnLaApp { datos: DatosEnLaBase(base), material, calendario: Arc::default(), desconexiones: Desconexiones::default() };
    datos.datos.reclamar("alumno").unwrap();
    for sub in ["material", "material-texto"] {
        fs::create_dir_all(carpeta.join(sub).join("1001")).unwrap();
        fs::write(carpeta.join(sub).join("1001/7-apunte.pdf"), "x").unwrap();
    }
    (datos, carpeta)
}

fn hay_material(carpeta: &Path) -> (bool, bool) {
    (carpeta.join("material/1001/7-apunte.pdf").exists(), carpeta.join("material-texto/1001/7-apunte.pdf").exists())
}

#[test]
fn entrar_con_otra_cuenta_borra_el_material_de_la_anterior_y_con_la_misma_no() {
    let (datos, carpeta) = datos("reclamar");
    datos.reclamar("ALUMNO").unwrap();
    assert_eq!(hay_material(&carpeta), (true, true));

    datos.reclamar("otra").unwrap();
    assert_eq!(hay_material(&carpeta), (false, false));
}

#[test]
fn cerrar_sesion_borra_el_material() {
    let (datos, carpeta) = datos("borrar");
    datos.borrar().unwrap();
    assert_eq!(hay_material(&carpeta), (false, false));
}

/// Un calendario conectado a un Google que no contesta, y dónde guarda la cuenta.
fn calendario_conectado(carpeta: &Path, base: Arc<Mutex<Base>>) -> (Arc<CalendarioDeLaApp>, Arc<PermisoDeLaApp>) {
    let http = Arc::new(HttpDeVerdad::new().unwrap());
    let cliente = ClienteDeGoogle { id: "cliente".into(), secreto: "secreto".into() };
    let almacen = ArchivoProtegido::new(carpeta.join("google.bin"));
    let cuenta = CuentaDeGoogle { refresh: Some("largo".into()), email: None, calendar_id: Some("cal1".into()), synced_at: None, leftover: None };
    almacen.escribir(&serde_json::to_vec(&cuenta).unwrap()).unwrap();
    let direcciones = DireccionesDeGoogle::falso("http://127.0.0.1:9");
    let permiso = Arc::new(PermisoDeGoogle::new(direcciones, cliente, Box::new(almacen), http.clone(), Arc::new(chrono::Local::now)));
    let api = CalendarioDeGoogle::new(http, permiso.clone());
    let carga = CargaDelCalendario::new(base, api, Box::new(IdEnLaCuenta(permiso.clone())), "UTC".into());
    let google = GoogleDeLaApp { permiso: permiso.clone(), abrir: Box::new(|_| {}) };
    let calendario = Arc::new(CalendarioDeLaCuenta::new(Some(google), carga, Arc::new(chrono::Local::now)));
    calendario.empezar();
    (calendario, permiso)
}

#[tokio::test]
async fn cerrar_sesion_desconecta_google_y_salir_puede_esperarlo() {
    let (datos, carpeta) = datos("google");
    let (calendario, permiso) = calendario_conectado(&carpeta, datos.datos.0.clone());
    let _ = datos.calendario.set(calendario);

    datos.borrar().unwrap();

    assert!(datos.desconexiones.esperar(Duration::from_secs(30)).await);
    // Sin conexión con Google el calendario queda anotado para borrarlo a mano, pero el permiso ya no está.
    let cuenta = permiso.cuenta().unwrap();
    assert_eq!((cuenta.refresh, cuenta.calendar_id.as_deref()), (None, Some("cal1")));
    assert!(cuenta.leftover.is_some());
}

#[tokio::test]
async fn retomar_la_misma_cuenta_no_desconecta_google() {
    let (datos, carpeta) = datos("google-misma");
    let (calendario, permiso) = calendario_conectado(&carpeta, datos.datos.0.clone());
    let _ = datos.calendario.set(calendario);

    datos.reclamar("alumno").unwrap();

    assert!(datos.desconexiones.esperar(Duration::from_secs(30)).await);
    assert_eq!(permiso.cuenta().unwrap().refresh.as_deref(), Some("largo"));
}
