//! Los casos de `tests/material-opener.test.ts`.

use std::fs;
use std::path::Path;

use chrono::{DateTime, FixedOffset, Local};

use super::*;
use crate::base::Reloj;
use crate::cifrado::clave_nueva;
use crate::guardado::Guardado;
use crate::material::pantalla::PantallaDelMaterial;
use crate::paginas::{CarpetaMaterial, Comision, ElementoMaterial, SeccionMaterial, SinLeer};

/// Qué pasa cuando se pide bajar un archivo.
#[derive(Clone, Copy, PartialEq)]
enum AlBajar {
    Baja,
    Falla,
    Frena,
}

/// Anota lo que se le pide al sistema y alrededor, en orden.
struct Hecho {
    base: Arc<Mutex<Base>>,
    hecho: Arc<Mutex<Vec<String>>>,
    al_bajar: Arc<Mutex<AlBajar>>,
    error_al_abrir: Arc<Mutex<Option<String>>>,
}

impl Escritorio for Hecho {
    fn abrir(&self, ruta: &Path) -> Result<(), String> {
        self.hecho.lock().unwrap().push(format!("abrir {}", relativa(ruta)));
        self.error_al_abrir.lock().unwrap().clone().map_or(Ok(()), Err)
    }

    fn abrir_en_el_navegador(&self, url: &str) -> Result<(), String> {
        self.hecho.lock().unwrap().push(format!("navegador {url}"));
        Ok(())
    }

    fn mostrar_en_la_carpeta(&self, ruta: &Path) {
        self.hecho.lock().unwrap().push(format!("carpeta {}", relativa(ruta)));
    }
}

impl AlrededorDeLaApertura for Hecho {
    async fn bajar_ahora(&self, _: &str, id: &str) -> Result<(), String> {
        self.hecho.lock().unwrap().push(format!("bajar {id}"));
        let al_bajar = *self.al_bajar.lock().unwrap();
        match al_bajar {
            AlBajar::Baja => bajar(&self.base, id),
            AlBajar::Falla => sql(&self.base, &format!("UPDATE material SET intentos = 1, fallo = 'MIeL respondió 404 al bajar el archivo' WHERE id = '{id}'")),
            AlBajar::Frena => return Err("Freno de emergencia activado: Lo detuviste con \"Detener todo\".".into()),
        }
        Ok(())
    }

    fn avisar_que_se_abrio(&self, _: &str, id: &str) {
        self.hecho.lock().unwrap().push(format!("avisar a MIeL {id}"));
    }

    fn al_cambiar(&self) {}
}

/// La ruta desde la carpeta del material, con `/`, para comparar en cualquier PC.
fn relativa(ruta: &Path) -> String {
    let texto = ruta.to_string_lossy().replace('\\', "/");
    texto[texto.find("material/").unwrap()..].to_string()
}

fn sql(base: &Arc<Mutex<Base>>, consulta: &str) {
    base.lock().unwrap().escribir(|tx| tx.execute_batch(consulta)).unwrap();
}

fn bajar(base: &Arc<Mutex<Base>>, id: &str) {
    sql(base, &format!("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id = '{id}'"));
}

fn archivo(id: &str, nombre: &str) -> ElementoMaterial {
    ElementoMaterial {
        id: id.into(),
        tipo: TipoDeElemento::Archivo,
        nombre: format!("Archivo {id}"),
        descripcion: None,
        lectura: "Obligatoria".into(),
        subida: "2026-08-10".into(),
        bytes: Some(1024),
        url: format!("/contenido/event/descargarElemento/comision/1001/a/{nombre}/id/{id}"),
        archivo: Some(nombre.into()),
    }
}

fn link(id: &str, tipo: TipoDeElemento, url: &str) -> ElementoMaterial {
    ElementoMaterial { tipo, url: url.into(), bytes: None, archivo: None, ..archivo(id, "x") }
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    raiz: PathBuf,
    hecho: Arc<Mutex<Vec<String>>>,
    al_bajar: Arc<Mutex<AlBajar>>,
    error_al_abrir: Arc<Mutex<Option<String>>>,
    abridor: AbridorDelMaterial<Hecho, Hecho>,
}

fn prueba(nombre: &str) -> Prueba {
    let raiz = std::env::temp_dir().join(format!("colmena-abrir-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    let ahora: DateTime<FixedOffset> = DateTime::parse_from_rfc3339("2026-10-28T12:00:00.000Z").unwrap();
    let reloj: Reloj = Arc::new(move || ahora);
    let base = Arc::new(Mutex::new(Base::abrir(raiz.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
    let guardado = Guardado::new(base.clone(), reloj);
    let sin_leer = SinLeer { mensajes: 0, foro: 0 };
    let comision = Comision { id: "1001".into(), nombre: "Álgebra".into(), codigo: "2001".into(), comision: "01".into(), rol: "Alumno/a".into(), sin_leer };
    guardado.guardar_comisiones(&[comision], None).unwrap();
    let elementos = vec![
        archivo("1", "guia.pdf"),
        archivo("2", "esquema.png"),
        archivo("3", "apunte.docx"),
        archivo("4", "instalador.exe"),
        link("5", TipoDeElemento::Link, "https://example.com/simulador"),
        link("6", TipoDeElemento::Video, "https://www.youtube.com/watch?v=prueba"),
        link("7", TipoDeElemento::Link, "javascript:alert(1)"),
    ];
    let seccion = SeccionMaterial { nombre: "Clase 1".into(), descripcion: None, elementos };
    guardado.guardar_material("1001", &[CarpetaMaterial { nombre: "Unidad 1".into(), descripcion: None, secciones: vec![seccion] }]).unwrap();
    let (hecho, al_bajar, error_al_abrir) = (Arc::default(), Arc::new(Mutex::new(AlBajar::Baja)), Arc::default());
    let sistema = || Hecho { base: base.clone(), hecho: Arc::clone(&hecho), al_bajar: Arc::clone(&al_bajar), error_al_abrir: Arc::clone(&error_al_abrir) };
    let archivos = Archivos::new(raiz.join("material"));
    let abridor = AbridorDelMaterial::new(base.clone(), archivos, sistema(), sistema(), Arc::new(move || ahora.with_timezone(&Local)));
    Prueba { base, raiz, hecho, al_bajar, error_al_abrir, abridor }
}

impl Prueba {
    fn hecho(&self) -> Vec<String> {
        self.hecho.lock().unwrap().clone()
    }

    fn sin_ver(&self, id: &str) -> bool {
        let pantalla = PantallaDelMaterial::new(self.base.clone(), Box::new(|| None), Archivos::new(self.raiz.join("material-texto")));
        let materia = pantalla.materia("1001").unwrap().unwrap();
        materia.carpetas[0].secciones[0].elementos.iter().find(|e| e.id == id).unwrap().sin_ver
    }

    async fn abrir(&self, id: &str) -> Apertura {
        self.abridor.abrir("1001", id).await.unwrap()
    }
}

fn visor(id: &str) -> Apertura {
    Apertura::Visor { url: format!("http://colmena-material.localhost/archivo/1001/{id}") }
}

fn error(motivo: &str) -> Apertura {
    Apertura::Error { motivo: motivo.into() }
}

#[tokio::test]
async fn un_pdf_o_una_imagen_bajados_van_al_visor_sin_volver_a_bajarlos_y_dejan_de_estar_sin_ver() {
    let p = prueba("visor");
    bajar(&p.base, "1");

    assert_eq!(p.abrir("1").await, visor("1"));
    assert!(p.hecho().is_empty());
    assert!(!p.sin_ver("1"));
    assert!(p.sin_ver("2"));
    // Como lo recibe la ventana.
    assert_eq!(serde_json::to_value(visor("1")).unwrap(), serde_json::json!({ "en": "visor", "url": "http://colmena-material.localhost/archivo/1001/1" }));
    assert_eq!(serde_json::to_value(Apertura::Afuera).unwrap(), serde_json::json!({ "en": "afuera" }));
}

#[tokio::test]
async fn uno_sin_bajar_se_baja_en_el_momento_y_despues_se_abre() {
    let p = prueba("sin-bajar");

    assert_eq!(p.abrir("2").await, visor("2"));
    assert_eq!(p.hecho(), ["bajar 2"]);
}

#[tokio::test]
async fn si_no_se_pudo_bajar_dice_por_que_y_sigue_sin_ver() {
    let p = prueba("no-se-pudo");
    *p.al_bajar.lock().unwrap() = AlBajar::Falla;
    assert_eq!(p.abrir("1").await, error("MIeL respondió 404 al bajar el archivo"));

    *p.al_bajar.lock().unwrap() = AlBajar::Frena;
    assert_eq!(p.abrir("1").await, error("Freno de emergencia activado: Lo detuviste con \"Detener todo\"."));
    assert!(p.sin_ver("1"));
}

#[tokio::test]
async fn un_documento_se_abre_con_su_programa_de_windows_desde_la_carpeta_de_la_materia() {
    let p = prueba("documento");
    bajar(&p.base, "3");

    assert_eq!(p.abrir("3").await, Apertura::Afuera);
    assert_eq!(p.hecho(), ["abrir material/1001/3-apunte.docx"]);

    *p.error_al_abrir.lock().unwrap() = Some("No hay ningún programa asociado".into());
    assert_eq!(p.abrir("3").await, error("No hay ningún programa asociado"));
}

#[tokio::test]
async fn un_programa_no_se_ejecuta_se_muestra_en_su_carpeta() {
    let p = prueba("programa");
    bajar(&p.base, "4");

    assert_eq!(p.abrir("4").await, Apertura::Afuera);
    p.abridor.abrir_afuera("1001", "4").unwrap();
    assert_eq!(p.hecho(), ["carpeta material/1001/4-instalador.exe", "carpeta material/1001/4-instalador.exe"]);
}

#[tokio::test]
async fn lo_que_ya_no_esta_en_miel_no_se_abre() {
    let p = prueba("no-esta");

    assert_eq!(p.abrir("99").await, error("Ese material ya no está en MIeL."));
}

#[tokio::test]
async fn un_link_o_un_video_se_abren_en_el_navegador_se_avisa_a_miel_y_dejan_de_estar_sin_ver() {
    let p = prueba("link");

    assert_eq!(p.abrir("5").await, Apertura::Afuera);
    assert_eq!(p.abrir("6").await, Apertura::Afuera);

    let esperado = ["navegador https://example.com/simulador", "avisar a MIeL 5", "navegador https://www.youtube.com/watch?v=prueba", "avisar a MIeL 6"];
    assert_eq!(p.hecho(), esperado);
    assert!(!p.sin_ver("5"));
}

#[tokio::test]
async fn una_direccion_que_no_es_http_o_https_no_se_abre() {
    let p = prueba("javascript");

    assert_eq!(p.abrir("7").await, error("La dirección no es una página web."));
    assert!(p.hecho().is_empty());
}

#[tokio::test]
async fn abrir_con_windows_y_mostrar_en_la_carpeta_solo_con_archivos_ya_bajados() {
    let p = prueba("desde-el-visor");
    assert_eq!(p.abridor.abrir_afuera("1001", "1"), Err("Ese archivo todavía no se bajó.".into()));
    assert_eq!(p.abridor.mostrar_en_la_carpeta("1001", "5"), Err("Ese archivo todavía no se bajó.".into()));

    bajar(&p.base, "1");
    p.abridor.abrir_afuera("1001", "1").unwrap();
    p.abridor.mostrar_en_la_carpeta("1001", "1").unwrap();
    assert_eq!(p.hecho(), ["abrir material/1001/1-guia.pdf", "carpeta material/1001/1-guia.pdf"]);
}

#[tokio::test]
async fn mostrar_la_carpeta_abre_la_de_la_materia_o_avisa_si_todavia_no_hay_nada() {
    let p = prueba("carpeta");
    assert_eq!(p.abridor.mostrar_la_carpeta("1001"), Err("Todavía no se bajó nada de esta materia.".into()));

    Archivos::new(p.raiz.join("material")).escribir("1001", "1-guia.pdf", b"%PDF").unwrap();
    p.abridor.mostrar_la_carpeta("1001").unwrap();
    assert_eq!(p.hecho(), ["abrir material/1001"]);
}

#[tokio::test]
async fn el_visor_solo_recibe_pdf_e_imagenes_ya_bajados() {
    let p = prueba("ruta");
    bajar(&p.base, "1");
    bajar(&p.base, "3");

    assert_eq!(p.abridor.ruta_del_visor("1001", "1").map(|r| relativa(&r)), Some("material/1001/1-guia.pdf".into()));
    for id in ["2", "3", "5", "99"] {
        assert_eq!(p.abridor.ruta_del_visor("1001", id), None, "{id}");
    }
}

#[test]
fn el_visor_recibe_cada_archivo_con_su_tipo() {
    assert_eq!(tipo_para_el_visor(Path::new("C:/material/1001/1-guia.PDF")), "application/pdf");
    assert_eq!(tipo_para_el_visor(Path::new("1-foto.jpeg")), "image/jpeg");
    assert_eq!(tipo_para_el_visor(Path::new("1-esquema.png")), "image/png");
    assert_eq!(tipo_para_el_visor(Path::new("1-sin-extension")), "application/octet-stream");
}

#[test]
fn el_visor_sirve_solo_lo_bajado_y_le_da_permiso_solo_a_la_ventana() {
    let carpeta = std::env::temp_dir().join(format!("colmena-visor-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let pdf = carpeta.join("1-guia.pdf");
    fs::write(&pdf, "pdf").unwrap();
    let pedir = |ruta: &str, origen: &str, desarrollo: bool| {
        let pedido = Request::builder().uri(format!("http://colmena-material.localhost{ruta}")).header("Origin", origen).body(Vec::new()).unwrap();
        servir_al_visor(&pedido, desarrollo, |comision_id, id| ((comision_id, id) == ("1001", "1")).then(|| pdf.clone()))
    };
    let permiso = |respuesta: &Response<Vec<u8>>| respuesta.headers().get("Access-Control-Allow-Origin").map(|p| p.to_str().unwrap().to_string());

    let respuesta = pedir("/archivo/1001/1", "http://tauri.localhost", false);
    assert_eq!((respuesta.status().as_u16(), respuesta.body().as_slice()), (200, &b"pdf"[..]));
    assert_eq!(respuesta.headers()["Content-Type"], "application/pdf");
    assert_eq!(respuesta.headers()["X-Content-Type-Options"], "nosniff");
    assert_eq!(respuesta.headers()["Vary"], "Origin");
    assert_eq!(permiso(&respuesta).as_deref(), Some("http://tauri.localhost"));

    assert_eq!(permiso(&pedir("/archivo/1001/1", "http://localhost:5174", true)).as_deref(), Some("http://localhost:5174"));
    assert_eq!(permiso(&pedir("/archivo/1001/1", "http://localhost:5174", false)), None);
    assert_eq!(permiso(&pedir("/archivo/1001/1", "https://example.com", true)), None);
    for ruta in ["/archivo/1001/2", "/archivo/1001", "/archivo/1001/1/x", "/otro/1001/1", "/archivo/../1", "/archivo/1001/a", "/"] {
        let respuesta = pedir(ruta, "http://tauri.localhost", false);
        assert_eq!((respuesta.status().as_u16(), respuesta.body().len()), (404, 0), "{ruta}");
    }
}
