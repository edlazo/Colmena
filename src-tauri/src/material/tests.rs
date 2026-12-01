//! Los casos de `fileName` y `DiskMaterialFiles` de `tests/material-downloader.test.ts`, y los de `formatOf`.

use super::*;

fn carpeta_nueva(nombre: &str) -> PathBuf {
    let carpeta = std::env::temp_dir().join(format!("colmena-material-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    carpeta
}

#[test]
fn el_nombre_saca_lo_que_windows_no_acepta_y_conserva_la_extension() {
    assert_eq!(nombre_del_archivo("7", Some("guía 1: vectores?.pdf")), "7-guía 1_ vectores_.pdf");
    assert_eq!(nombre_del_archivo("7", Some("a/b\\c.pdf")), "7-a_b_c.pdf");
    assert_eq!(nombre_del_archivo("7", Some("termina en punto. ")), "7-termina en punto");
    let largo = nombre_del_archivo("7", Some(&format!("{}.pdf", "x".repeat(200))));
    assert!(largo.starts_with("7-x") && largo.ends_with("x.pdf"), "{largo}");
    assert_eq!(largo.len(), 122);
    assert_eq!(nombre_del_archivo("7", None), "7-archivo");
    assert_eq!(nombre_del_archivo("7", Some("...")), "7-archivo");
    // Se cuenta como en JavaScript: una letra con acento es una sola.
    assert_eq!(nombre_del_archivo("7", Some(&"é".repeat(130))).chars().count(), 122);
}

#[test]
fn el_formato_sale_de_la_extension() {
    let archivo = |nombre: &str| formato(&TipoDeElemento::Archivo, Some(nombre));
    assert_eq!(archivo("Guía.PDF"), Formato::Pdf);
    assert_eq!(archivo("foto.jpeg"), Formato::Imagen);
    assert_eq!(archivo("tp.docx"), Formato::Documento);
    assert_eq!(archivo("clase.pptx"), Formato::Presentacion);
    assert_eq!(archivo("notas.csv"), Formato::Planilla);
    assert_eq!(archivo("todo.7z"), Formato::Comprimido);
    // Un SVG puede traer código: no va al visor.
    assert_eq!(archivo("dibujo.svg"), Formato::Otro);
    assert_eq!(archivo("sin-extension"), Formato::Otro);
    assert_eq!(archivo("raro.p-d"), Formato::Otro);
    assert_eq!(formato(&TipoDeElemento::Archivo, None), Formato::Otro);
    assert_eq!(formato(&TipoDeElemento::Link, None), Formato::Link);
    assert_eq!(formato(&TipoDeElemento::Video, Some("a.pdf")), Formato::Video);
}

#[test]
fn guarda_en_una_carpeta_por_comision_lista_lo_guardado_y_borra() {
    let raiz = carpeta_nueva("guarda");
    let archivos = Archivos::new(raiz.clone());
    archivos.escribir("1001", "1-a.pdf", b"uno").unwrap();
    archivos.escribir("1001", "1-a.pdf", "otra versión".as_bytes()).unwrap();
    archivos.escribir("1002", "3-c.pdf", b"").unwrap();

    assert_eq!(fs::read_to_string(raiz.join("1001").join("1-a.pdf")).unwrap(), "otra versión");
    let lista = archivos.lista().unwrap();
    assert_eq!(lista, BTreeMap::from([("1001".into(), vec!["1-a.pdf".to_string()]), ("1002".into(), vec!["3-c.pdf".to_string()])]));

    archivos.borrar("1001", Some("1-a.pdf")).unwrap();
    archivos.borrar("1002", None).unwrap();
    // Lo que ya no está no es un error.
    archivos.borrar("1002", None).unwrap();
    archivos.borrar("1001", Some("1-a.pdf")).unwrap();
    assert_eq!(archivos.lista().unwrap(), BTreeMap::from([("1001".into(), vec![])]));
}

#[cfg(windows)]
#[test]
fn en_windows_lo_guardado_queda_marcado_como_venido_de_internet() {
    let raiz = carpeta_nueva("marca");
    Archivos::new(raiz.clone()).escribir("1001", "1-a.doc", b"uno").unwrap();

    let marca = fs::read_to_string(raiz.join("1001").join("1-a.doc:Zone.Identifier")).unwrap();
    assert_eq!(marca, "[ZoneTransfer]\r\nZoneId=3\r\n");
    assert_eq!(Archivos::new(raiz).lista().unwrap()["1001"], ["1-a.doc"]);
}

#[test]
fn sin_carpeta_todavia_no_hay_nada() {
    assert!(Archivos::new(carpeta_nueva("no-existe").join("no-existe")).lista().unwrap().is_empty());
}

#[test]
fn no_escribe_ni_borra_fuera_de_su_carpeta() {
    let archivos = Archivos::new(carpeta_nueva("afuera"));

    assert!(archivos.escribir("..", "x.pdf", b"").is_err());
    assert!(archivos.escribir("1001", "../x.pdf", b"").is_err());
    assert!(archivos.escribir("1001", "..", b"").is_err());
    assert!(archivos.escribir("1001", "C:x.pdf", b"").is_err());
    assert!(archivos.borrar("1001", Some("..\\..\\x")).is_err());
    assert!(archivos.carpeta("../1001").is_err());
}
