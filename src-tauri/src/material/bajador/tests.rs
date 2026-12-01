//! Los casos de `tests/material-downloader.test.ts`. Los del texto de los PDF cambian: el texto lo saca la ventana,
//! así que acá solo se ve que al bajar una versión nueva se borra el de la anterior.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{DateTime, FixedOffset, Local};

use super::*;
use crate::base::Reloj;
use crate::cifrado::clave_nueva;
use crate::guardado::Guardado;
use crate::paginas::{CarpetaMaterial, Comision, ElementoMaterial, SeccionMaterial, SinLeer};
use crate::sesion::ErrorDeMiel;

/// MIeL de mentira: devuelve los bytes del archivo pedido o el error que se le cargue, y anota lo que le piden.
#[derive(Default)]
struct MielFalso {
    pedidos: Mutex<Vec<(String, Clase)>>,
    errores: Mutex<HashMap<String, VecDeque<ErrorDeLectura>>>,
    retomadas: AtomicUsize,
}

impl PaginasDelMaterial for &'static MielFalso {
    async fn bajar(&self, ruta: &str, clase: Clase, _: &CancellationToken) -> Result<Vec<u8>, ErrorDeLectura> {
        self.pedidos.lock().unwrap().push((ruta.into(), clase));
        if let Some(err) = self.errores.lock().unwrap().get_mut(ruta).and_then(VecDeque::pop_front) {
            return Err(err);
        }
        Ok(format!("contenido de {ruta}").into_bytes())
    }

    async fn retomar_la_sesion(&self) -> bool {
        self.retomadas.fetch_add(1, Ordering::SeqCst);
        true
    }
}

impl MielFalso {
    fn fallar(&self, ruta: &str, errores: impl IntoIterator<Item = ErrorDeLectura>) {
        self.errores.lock().unwrap().insert(ruta.into(), errores.into_iter().collect());
    }

    fn ultimo(&self) -> (String, Clase) {
        self.pedidos.lock().unwrap().last().cloned().unwrap()
    }
}

fn comision(id: &str, codigo: &str) -> Comision {
    Comision {
        id: id.into(),
        nombre: format!("Materia {id}"),
        codigo: codigo.into(),
        comision: "01-1300".into(),
        rol: "Alumno/a".into(),
        sin_leer: SinLeer { mensajes: 0, foro: 0 },
    }
}

fn url(id: &str) -> String {
    format!("/contenido/event/descargarElemento/comision/1/a/a{id}.pdf/id/{id}")
}

fn archivo(id: &str) -> ElementoMaterial {
    ElementoMaterial {
        id: id.into(),
        tipo: TipoDeElemento::Archivo,
        nombre: format!("Archivo {id}"),
        descripcion: None,
        lectura: "Obligatoria".into(),
        subida: "2026-08-10".into(),
        bytes: Some(1024),
        url: url(id),
        archivo: Some(format!("a{id}.pdf")),
    }
}

fn link() -> ElementoMaterial {
    ElementoMaterial { tipo: TipoDeElemento::Link, url: "https://example.com".into(), bytes: None, archivo: None, ..archivo("9") }
}

fn materia(elementos: Vec<ElementoMaterial>) -> Vec<CarpetaMaterial> {
    let seccion = SeccionMaterial { nombre: "Clase 1".into(), descripcion: None, elementos };
    vec![CarpetaMaterial { nombre: "Unidad 1".into(), descripcion: None, secciones: vec![seccion] }]
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    guardado: Guardado,
    miel: &'static MielFalso,
    raiz: PathBuf,
    bajador: Bajador<&'static MielFalso>,
}

fn prueba(nombre: &str) -> Prueba {
    let raiz = std::env::temp_dir().join(format!("colmena-bajador-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    let ahora: DateTime<FixedOffset> = DateTime::parse_from_rfc3339("2026-10-28T12:00:00.000Z").unwrap();
    let reloj: Reloj = Arc::new(move || ahora);
    let base = Arc::new(Mutex::new(Base::abrir(raiz.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
    let guardado = Guardado::new(base.clone(), reloj);
    let miel: &'static MielFalso = Box::leak(Box::default());
    let (archivos, textos) = (Archivos::new(raiz.join("material")), Archivos::new(raiz.join("material-texto")));
    let bajador = Bajador::new(base.clone(), miel, archivos, textos, Arc::new(move || ahora.with_timezone(&Local)));
    // Tutorías no es de la carrera: queda sin seguir.
    guardado.guardar_comisiones(&[comision("1001", "2001"), comision("1002", "2002"), comision("9001", "TUTO")], None).unwrap();
    guardado.guardar_material("1001", &materia(vec![archivo("1"), link(), archivo("2")])).unwrap();
    guardado.guardar_material("1002", &materia(vec![archivo("3")])).unwrap();
    guardado.guardar_material("9001", &materia(vec![archivo("4")])).unwrap();
    Prueba { base, guardado, miel, raiz, bajador }
}

fn ids(lista: &[ArchivoPendiente]) -> Vec<String> {
    lista.iter().map(|a| format!("{}/{}", a.comision_id, a.id)).collect()
}

impl Prueba {
    fn pendientes(&self, primera: bool) -> Vec<ArchivoPendiente> {
        self.bajador.pendientes(primera, 100).unwrap()
    }

    async fn bajar(&self, archivo: &ArchivoPendiente) -> Result<bool, CorteDeLaBajada> {
        self.bajador.bajar(archivo, &CancellationToken::new(), false).await
    }

    /// Baja todo lo de la primera bajada y la da por terminada.
    async fn primera_hecha(&self) -> Vec<String> {
        for archivo in self.pendientes(true) {
            self.bajar(&archivo).await.unwrap();
        }
        self.bajador.terminar_la_primera().unwrap()
    }

    fn sql(&self, consulta: &str) {
        self.base.lock().unwrap().escribir(|tx| tx.execute_batch(consulta)).unwrap();
    }

    fn intentos_y_fallo(&self, id: &str) -> (i64, Option<String>) {
        let base = self.base.lock().unwrap();
        base.conexion().query_row("SELECT intentos, fallo FROM material WHERE id = ?", [id], |f| Ok((f.get(0)?, f.get(1)?))).unwrap()
    }

    fn en_la_pc(&self, carpeta: &str) -> BTreeMap<String, Vec<String>> {
        Archivos::new(self.raiz.join(carpeta)).lista().unwrap()
    }
}

fn freno() -> ErrorDeLectura {
    ErrorDePedido::Frenado("Freno de emergencia activado".into()).into()
}

#[tokio::test]
async fn la_primera_bajada_trae_los_archivos_de_las_materias_seguidas_sin_links_ni_videos_en_el_orden_de_miel() {
    let p = prueba("primera");
    let pendientes = p.pendientes(true);

    assert_eq!(ids(&pendientes), ["1001/1", "1001/2", "1002/3"]);
    assert!(pendientes.iter().all(|a| a.primera));
    assert!(p.pendientes(false).is_empty());
    assert!(p.bajador.pendientes(true, 0).unwrap().is_empty());
}

#[tokio::test]
async fn no_se_baja_nada_de_una_materia_cuya_lista_todavia_no_se_leyo() {
    let p = prueba("sin-leer");
    p.sql("UPDATE comisiones SET material_leido_el = NULL WHERE id = '1002'");

    assert_eq!(ids(&p.pendientes(true)), ["1001/1", "1001/2"]);
}

#[tokio::test]
async fn cada_archivo_bajado_queda_con_el_numero_y_su_nombre_y_se_pide_como_primera_bajada() {
    let p = prueba("nombre");
    let primero = p.bajador.pendientes(true, 1).unwrap().remove(0);

    assert!(p.bajar(&primero).await.unwrap());

    assert_eq!(*p.miel.pedidos.lock().unwrap(), [(url("1"), Clase::PrimeraBajada)]);
    assert_eq!(p.en_la_pc("material")["1001"], ["1-a1.pdf"]);
    assert_eq!(fs::read_to_string(p.raiz.join("material/1001/1-a1.pdf")).unwrap(), format!("contenido de {}", url("1")));
    assert_eq!(ids(&p.pendientes(true)), ["1001/2", "1002/3"]);
}

#[tokio::test]
async fn al_terminar_la_primera_bajada_avisa_una_sola_vez_y_despues_baja_lo_nuevo_y_lo_que_cambio() {
    let p = prueba("despues");
    assert_eq!(p.primera_hecha().await, ["1001", "1002"]);
    assert!(p.bajador.terminar_la_primera().unwrap().is_empty());
    let bajada_el: String = p.base.lock().unwrap().conexion().query_row("SELECT material_bajado_el FROM comisiones WHERE id = '1001'", [], |f| f.get(0)).unwrap();
    assert_eq!(bajada_el, "2026-10-28T12:00:00.000Z");

    let cambiado = ElementoMaterial { subida: "2026-10-01".into(), ..archivo("1") };
    p.guardado.guardar_material("1001", &materia(vec![cambiado, link(), archivo("2"), archivo("5")])).unwrap();
    let pendientes = p.pendientes(false);

    assert_eq!(ids(&pendientes), ["1001/1", "1001/5"]);
    assert!(pendientes.iter().all(|a| !a.primera));
    p.bajar(&pendientes[0]).await.unwrap();
    assert_eq!(p.miel.ultimo(), (url("1"), Clase::Vuelta));
}

#[tokio::test]
async fn un_archivo_que_falla_queda_con_el_motivo_y_se_reintenta_hasta_el_maximo_de_intentos() {
    let p = prueba("falla");
    let no_esta = || ErrorDePedido::Inesperada("MIeL respondió 404 al bajar el archivo".into()).into();
    p.miel.fallar(&url("1"), (0..=MAX_INTENTOS).map(|_| no_esta()));

    assert_eq!(p.primera_hecha().await, ["1001", "1002"]);
    assert_eq!(p.intentos_y_fallo("1"), (1, Some("MIeL respondió 404 al bajar el archivo".into())));

    for _ in 1..MAX_INTENTOS {
        assert_eq!(ids(&p.pendientes(false)), ["1001/1"]);
        assert!(!p.bajar(&p.pendientes(false)[0]).await.unwrap());
    }
    assert!(p.pendientes(false).is_empty());

    // "Bajar ahora" lo intenta igual, como pedido del usuario.
    let ahora = p.bajador.uno("1001", "1").unwrap().unwrap();
    assert!(!ahora.primera);
    assert!(!p.bajador.bajar(&ahora, &CancellationToken::new(), true).await.unwrap());
    assert_eq!(p.miel.ultimo().1, Clase::Manual);
}

#[tokio::test]
async fn si_la_sesion_vencio_entra_de_nuevo_y_lo_baja() {
    let p = prueba("vencida");
    p.miel.fallar(&url("1"), [ErrorDePagina::SinSesion.into()]);

    assert!(p.bajar(&p.pendientes(true)[0]).await.unwrap());
    assert_eq!(p.miel.retomadas.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn el_freno_no_cuenta_como_intento_fallido_corta_la_bajada() {
    let p = prueba("freno");
    p.miel.fallar(&url("1"), [freno()]);

    let corte = p.bajar(&p.pendientes(true)[0]).await.unwrap_err();

    assert!(matches!(corte, CorteDeLaBajada::Miel(err) if err.es_del_freno()));
    assert_eq!(p.intentos_y_fallo("1"), (0, None));
}

#[tokio::test]
async fn sin_conexion_o_si_la_sesion_no_se_pudo_recuperar_no_gasta_intentos() {
    let p = prueba("sin-conexion");
    p.miel.fallar(&url("1"), [ErrorDePedido::Miel(ErrorDeMiel::Red).into()]);
    assert!(p.bajar(&p.pendientes(true)[0]).await.is_err());

    p.miel.fallar(&url("1"), [ErrorDePagina::SinSesion.into(), ErrorDePagina::SinSesion.into()]);
    assert!(p.bajar(&p.pendientes(true)[0]).await.is_err());

    assert_eq!(p.intentos_y_fallo("1"), (0, None));
}

#[tokio::test]
async fn un_corte_no_guarda_el_archivo_ni_gasta_intentos() {
    let p = prueba("corte");
    let cancelar = CancellationToken::new();
    cancelar.cancel();

    assert!(p.bajador.bajar(&p.pendientes(true)[0], &cancelar, false).await.is_err());

    assert!(p.en_la_pc("material").is_empty());
    assert_eq!(p.intentos_y_fallo("1"), (0, None));
}

#[tokio::test]
async fn bajar_ahora_no_aplica_a_un_link_ni_a_un_archivo_que_ya_esta_al_dia() {
    let p = prueba("al-dia");
    p.primera_hecha().await;

    assert_eq!(p.bajador.uno("1001", "9").unwrap(), None);
    assert_eq!(p.bajador.uno("1001", "1").unwrap(), None);
}

#[tokio::test]
async fn la_limpieza_borra_lo_que_ya_no_esta_en_miel_y_las_materias_que_ya_no_figuran_y_conserva_las_que_no_se_siguen() {
    let p = prueba("limpieza");
    p.primera_hecha().await;
    let material = Archivos::new(p.raiz.join("material"));
    material.escribir("9001", &nombre_del_archivo("4", Some("a4.pdf")), b"").unwrap();
    // Lo que quedó a medio escribir si la app se cortó.
    fs::write(p.raiz.join("material/1001/2-a2.pdf.part"), "a medias").unwrap();

    p.guardado.guardar_material("1001", &materia(vec![archivo("2")])).unwrap();
    p.guardado.guardar_comisiones(&[comision("1001", "2001"), comision("9001", "TUTO")], None).unwrap();
    p.bajador.limpiar().unwrap();

    let esperado = BTreeMap::from([("1001".to_string(), vec!["2-a2.pdf".to_string()]), ("9001".to_string(), vec!["4-a4.pdf".to_string()])]);
    assert_eq!(p.en_la_pc("material"), esperado);
}

#[tokio::test]
async fn al_bajar_una_version_nueva_de_un_pdf_se_borra_el_texto_de_la_anterior() {
    let p = prueba("texto");
    p.primera_hecha().await;
    let textos = Archivos::new(p.raiz.join("material-texto"));
    textos.escribir("1001", "1-a1.pdf.txt", "versión anterior".as_bytes()).unwrap();
    textos.escribir("1001", "2-a2.pdf.txt", "sigue igual".as_bytes()).unwrap();

    let cambiado = ElementoMaterial { bytes: Some(2048), ..archivo("1") };
    p.guardado.guardar_material("1001", &materia(vec![cambiado, link(), archivo("2")])).unwrap();
    assert!(p.bajar(&p.pendientes(false)[0]).await.unwrap());

    assert_eq!(p.en_la_pc("material-texto")["1001"], ["2-a2.pdf.txt"]);
}

#[tokio::test]
async fn si_el_texto_anterior_no_se_puede_borrar_la_bajada_vale_igual() {
    let p = prueba("texto-trabado");
    // Una carpeta con ese nombre no se borra como archivo.
    let trabado = p.raiz.join("material-texto/1001/1-a1.pdf.txt");
    fs::create_dir_all(trabado.join("x")).unwrap();

    assert!(p.bajar(&p.pendientes(true)[0]).await.unwrap());

    assert!(trabado.exists());
    assert!(p.pendientes(true).iter().all(|a| a.id != "1"));
}

#[tokio::test]
async fn la_limpieza_borra_el_texto_de_lo_que_ya_no_esta_y_borrar_todo_deja_la_pc_sin_material() {
    let p = prueba("borrar");
    p.primera_hecha().await;
    let textos = Archivos::new(p.raiz.join("material-texto"));
    for (comision, nombre) in [("1001", "1-a1.pdf.txt"), ("1001", "7-ya-no-esta.pdf.txt"), ("5555", "1-de-otra.pdf.txt")] {
        textos.escribir(comision, nombre, b"").unwrap();
    }

    p.bajador.limpiar().unwrap();
    assert_eq!(p.en_la_pc("material-texto"), BTreeMap::from([("1001".to_string(), vec!["1-a1.pdf.txt".to_string()])]));

    p.bajador.borrar_todo().unwrap();
    assert!(p.en_la_pc("material").is_empty());
    assert!(p.en_la_pc("material-texto").is_empty());
}
