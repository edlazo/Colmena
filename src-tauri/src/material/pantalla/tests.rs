//! Los casos de `tests/material-service.test.ts`.

use std::path::PathBuf;

use chrono::{DateTime, FixedOffset};
use serde_json::json;

use super::*;
use crate::base::Reloj;
use crate::cifrado::clave_nueva;
use crate::guardado::Guardado;
use crate::paginas::{CarpetaMaterial, Comision, ElementoMaterial, SeccionMaterial, SinLeer};

fn comision(id: &str, nombre: &str, codigo: &str) -> Comision {
    let sin_leer = SinLeer { mensajes: 0, foro: 0 };
    Comision { id: id.into(), nombre: nombre.into(), codigo: codigo.into(), comision: "01-1300".into(), rol: "Alumno/a".into(), sin_leer }
}

fn archivo(id: &str, nombre: &str, archivo: &str) -> ElementoMaterial {
    ElementoMaterial {
        id: id.into(),
        tipo: TipoDeElemento::Archivo,
        nombre: nombre.into(),
        descripcion: None,
        lectura: "Obligatoria".into(),
        subida: "2026-08-10".into(),
        bytes: Some(2048),
        url: format!("/contenido/event/descargarElemento/comision/1/a/{archivo}/id/{id}"),
        archivo: Some(archivo.into()),
    }
}

fn link(id: &str, nombre: &str, tipo: TipoDeElemento) -> ElementoMaterial {
    ElementoMaterial {
        id: id.into(),
        tipo,
        nombre: nombre.into(),
        descripcion: None,
        lectura: "Complementaria".into(),
        subida: "2026-09-01".into(),
        bytes: None,
        url: "https://example.com/a".into(),
        archivo: None,
    }
}

fn carpeta(nombre: &str, descripcion: Option<&str>, secciones: Vec<(&str, Vec<ElementoMaterial>)>) -> CarpetaMaterial {
    let secciones = secciones.into_iter().map(|(nombre, elementos)| SeccionMaterial { nombre: nombre.into(), descripcion: None, elementos }).collect();
    CarpetaMaterial { nombre: nombre.into(), descripcion: descripcion.map(str::to_string), secciones }
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    guardado: Guardado,
    textos: PathBuf,
    bajando: Arc<Mutex<Option<(String, String)>>>,
    pantalla: PantallaDelMaterial,
}

fn prueba(nombre: &str) -> Prueba {
    let raiz = std::env::temp_dir().join(format!("colmena-pantalla-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    let ahora: DateTime<FixedOffset> = DateTime::parse_from_rfc3339("2026-10-28T12:00:00.000Z").unwrap();
    let reloj: Reloj = Arc::new(move || ahora);
    let base = Arc::new(Mutex::new(Base::abrir(raiz.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
    let guardado = Guardado::new(base.clone(), reloj);
    let bajando: Arc<Mutex<Option<(String, String)>>> = Arc::default();
    let visto = bajando.clone();
    let textos = raiz.join("material-texto");
    let pantalla = PantallaDelMaterial::new(base.clone(), Box::new(move || visto.lock().unwrap().clone()), Archivos::new(textos.clone()));
    // Tutorías no es de la carrera: queda sin seguir.
    let comisiones = [comision("1001", "Álgebra", "2001"), comision("1002", "Física", "2002"), comision("9001", "Tutorías", "TUTO")];
    guardado.guardar_comisiones(&comisiones, None).unwrap();
    let vectores = ElementoMaterial { descripcion: Some("Producto escalar".into()), ..archivo("1", "Teoría de vectores", "vectores.pdf") };
    let guia = ElementoMaterial { lectura: "Complementaria".into(), subida: "2026-09-15".into(), ..archivo("3", "Guía 1", "guia-1.docx") };
    let algebra = vec![
        carpeta(
            "Unidad 1: Vectores",
            Some("Primer tema"),
            vec![("Clase 1", vec![vectores, link("2", "Simulador", TipoDeElemento::Link)]), ("Guías", vec![guia])],
        ),
        carpeta(
            "Unidad 2: Matrices",
            None,
            vec![("Clase 2", vec![archivo("4", "Esquema", "esquema.png"), link("5", "Clase grabada", TipoDeElemento::Video)])],
        ),
    ];
    guardado.guardar_material("1001", &algebra).unwrap();
    guardado.guardar_material("1002", &[carpeta("Programa", None, vec![("Programa", vec![archivo("6", "Programa de Física", "programa.pdf")])])]).unwrap();
    guardado.guardar_material("9001", &[carpeta("Tutorías", None, vec![("Info", vec![archivo("7", "Vectores para tutorías", "tuto.pdf")])])]).unwrap();
    Prueba { base, guardado, textos, bajando, pantalla }
}

impl Prueba {
    fn sql(&self, consulta: &str) {
        self.base.lock().unwrap().escribir(|tx| tx.execute_batch(consulta)).unwrap();
    }

    fn ids(&self, busqueda: Busqueda) -> Vec<String> {
        self.pantalla.buscar(&busqueda).unwrap().into_iter().map(|r| r.elemento.id).collect()
    }

    fn texto(&self, nombre: &str, texto: &str) {
        fs::create_dir_all(self.textos.join("1001")).unwrap();
        fs::write(self.textos.join("1001").join(nombre), texto).unwrap();
    }
}

fn con_texto(texto: &str) -> Busqueda {
    Busqueda { texto: texto.into(), ..Busqueda::default() }
}

#[test]
fn arma_carpetas_y_secciones_en_el_orden_de_miel_con_el_formato_y_el_estado_de_cada_elemento() {
    let p = prueba("materia");
    let materia = p.pantalla.materia("1001").unwrap().unwrap();

    assert!(materia.leido_el.is_some());
    let forma: Vec<_> = materia
        .carpetas
        .iter()
        .map(|c| (c.nombre.as_str(), c.descripcion.as_deref(), c.secciones.iter().map(|s| (s.nombre.as_str(), s.elementos.iter().map(|e| e.id.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>()))
        .collect();
    assert_eq!(
        forma,
        [
            ("Unidad 1: Vectores", Some("Primer tema"), vec![("Clase 1", vec!["1", "2"]), ("Guías", vec!["3"])]),
            ("Unidad 2: Matrices", None, vec![("Clase 2", vec!["4", "5"])]),
        ]
    );
    // Como lo recibe la ventana.
    assert_eq!(
        serde_json::to_value(&materia.carpetas[0].secciones[0].elementos).unwrap(),
        json!([
            {
                "id": "1", "formato": "pdf", "nombre": "Teoría de vectores", "descripcion": "Producto escalar", "lectura": "Obligatoria",
                "subida": "2026-08-10", "bytes": 2048, "estado": "por-bajar", "motivo": null, "sinVer": true
            },
            {
                "id": "2", "formato": "link", "nombre": "Simulador", "descripcion": null, "lectura": "Complementaria",
                "subida": "2026-09-01", "bytes": null, "estado": null, "motivo": null, "sinVer": true
            }
        ])
    );
}

#[test]
fn una_materia_cuya_lista_no_se_leyo_no_tiene_carpetas_y_una_que_ya_no_esta_en_miel_es_none() {
    let p = prueba("sin-leer");
    p.guardado.guardar_comisiones(&[comision("1003", "Química", "2003")], None).unwrap();

    let materia = p.pantalla.materia("1003").unwrap().unwrap();
    assert_eq!(serde_json::to_value(materia).unwrap(), json!({ "comisionId": "1003", "leidoEl": null, "carpetas": [] }));
    assert_eq!(p.pantalla.materia("5555").unwrap(), None);
}

#[test]
fn busca_en_nombre_descripcion_carpeta_y_seccion_sin_acentos_ni_mayusculas_solo_en_las_materias_seguidas() {
    let p = prueba("busca");

    assert_eq!(p.ids(con_texto("VECTORES")), ["1", "2", "3"]);
    assert_eq!(p.ids(con_texto("escalar")), ["1"]);
    assert_eq!(p.ids(con_texto("guias")), ["3"]);
    assert_eq!(p.ids(con_texto("teoria vectores")), ["1"]);
    assert_eq!(p.ids(con_texto("")), ["1", "2", "3", "4", "5", "6"]);
}

#[test]
fn cada_resultado_dice_su_materia_su_carpeta_y_su_seccion() {
    let p = prueba("resultado");

    let resultados = serde_json::to_value(p.pantalla.buscar(&con_texto("programa")).unwrap()).unwrap();

    assert_eq!(resultados.as_array().unwrap().len(), 1);
    let r = &resultados[0];
    assert_eq!((&r["id"], &r["comisionId"], &r["materia"], &r["carpeta"], &r["seccion"]), (&json!("6"), &json!("1002"), &json!("Física"), &json!("Programa"), &json!("Programa")));
    assert_eq!(r["formato"], "pdf");
}

#[test]
fn filtra_por_formato_lectura_fecha_de_subida_y_sin_ver() {
    let p = prueba("filtros");

    assert_eq!(p.ids(Busqueda { formatos: Some(vec![Formato::Pdf, Formato::Video]), ..con_texto("") }), ["1", "5", "6"]);
    assert_eq!(p.ids(Busqueda { obligatoria: Some(false), ..con_texto("") }), ["2", "3", "5"]);
    assert_eq!(p.ids(Busqueda { desde: Some("2026-09-01".into()), hasta: Some("2026-09-01".into()), ..con_texto("") }), ["2", "5"]);
    assert!(p.ids(Busqueda { sin_ver: Some(false), ..con_texto("") }).is_empty());
}

#[test]
fn en_los_pdf_bajados_busca_tambien_en_su_texto_que_lee_del_disco_una_vez_por_version() {
    let p = prueba("texto");
    // Hay texto de una guía de Word y de un PDF sin bajar: no cuentan.
    p.texto("1-vectores.pdf.txt", "El teorema de PITÁGORAS");
    p.texto("3-guia-1.docx.txt", "pitagoras");
    fs::create_dir_all(p.textos.join("1002")).unwrap();
    fs::write(p.textos.join("1002").join("6-programa.pdf.txt"), "pitagoras").unwrap();
    p.sql("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id IN ('1', '3')");

    assert_eq!(p.ids(con_texto("pitagoras")), ["1"]);
    assert_eq!(p.ids(con_texto("teorema vectores")), ["1"]);
    assert_eq!(p.ids(con_texto("")).len(), 6);

    // Ya leído: cambiarlo en el disco no cambia nada hasta que llega otra versión.
    p.texto("1-vectores.pdf.txt", "Producto cruz");
    assert_eq!(p.ids(con_texto("pitagoras")), ["1"]);
    p.sql("UPDATE material SET subida = '2026-10-01', bajado_de = '2026-10-01|2048' WHERE id = '1'");
    assert!(p.ids(con_texto("pitagoras")).is_empty());
    assert_eq!(p.ids(con_texto("cruz")), ["1"]);
}

#[test]
fn un_pdf_cuyo_texto_todavia_no_se_saco_aparece_en_cuanto_esta() {
    let p = prueba("sin-texto");
    p.sql("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id = '1'");

    assert!(p.ids(con_texto("pitagoras")).is_empty());
    p.texto("1-vectores.pdf.txt", "Pitágoras");
    assert_eq!(p.ids(con_texto("pitagoras")), ["1"]);
}

#[test]
fn el_progreso_cuenta_los_archivos_de_las_materias_seguidas_sin_links_ni_videos_y_lista_los_que_faltan() {
    let p = prueba("progreso");

    let progreso = serde_json::to_value(p.pantalla.progreso().unwrap()).unwrap();

    assert_eq!((&progreso["bajados"], &progreso["total"]), (&json!(0), &json!(4)));
    assert_eq!(
        progreso["porMateria"],
        json!([
            { "comisionId": "1001", "materia": "Álgebra", "bajados": 0, "total": 3, "bytesEnLaPc": 0 },
            { "comisionId": "1002", "materia": "Física", "bajados": 0, "total": 1, "bytesEnLaPc": 0 }
        ])
    );
    let faltan: Vec<String> = progreso["faltan"].as_array().unwrap().iter().map(|f| format!("{}/{} {}", f["comisionId"].as_str().unwrap(), f["id"].as_str().unwrap(), f["estado"].as_str().unwrap())).collect();
    assert_eq!(faltan, ["1001/1 por-bajar", "1001/3 por-bajar", "1001/4 por-bajar", "1002/6 por-bajar"]);
}

#[test]
fn muestra_lo_bajado_lo_que_se_esta_bajando_y_lo_que_no_se_pudo_bajar_con_su_motivo() {
    let p = prueba("estados");
    p.sql(
        "UPDATE material SET bajado_de = subida || '|' || bytes WHERE id IN ('1', '6');
         UPDATE material SET intentos = 1, fallo = 'MIeL respondió 404 al bajar el archivo' WHERE id = '3';
         UPDATE material SET bajado_de = '2020-01-01|2048' WHERE id = '4';",
    );
    // Una versión vieja en la PC: MIeL muestra otra fecha, así que falta bajarla de nuevo.
    *p.bajando.lock().unwrap() = Some(("1001".into(), "4".into()));

    let estados: Vec<(String, Option<EstadoDeArchivo>, Option<String>)> = p
        .pantalla
        .materia("1001")
        .unwrap()
        .unwrap()
        .carpetas
        .into_iter()
        .flat_map(|c| c.secciones)
        .flat_map(|s| s.elementos)
        .map(|e| (e.id, e.estado, e.motivo))
        .collect();
    let motivo = Some("MIeL respondió 404 al bajar el archivo".to_string());
    assert_eq!(
        estados,
        [
            ("1".into(), Some(EstadoDeArchivo::Bajado), None),
            ("2".into(), None, None),
            ("3".into(), Some(EstadoDeArchivo::NoSePudo), motivo),
            ("4".into(), Some(EstadoDeArchivo::Bajando), None),
            ("5".into(), None, None),
        ]
    );

    *p.bajando.lock().unwrap() = None;
    let progreso = p.pantalla.progreso().unwrap();
    assert_eq!(progreso.bajados, 2);
    assert_eq!(
        progreso.por_materia.iter().map(|m| (m.bajados, m.total, m.bytes_en_la_pc)).collect::<Vec<_>>(),
        [(1, 3, 2048), (1, 1, 2048)]
    );
    assert_eq!(progreso.faltan.iter().map(|f| (f.id.as_str(), f.estado)).collect::<Vec<_>>(), [("3", EstadoDeArchivo::NoSePudo), ("4", EstadoDeArchivo::PorBajar)]);
}

#[test]
fn deja_pasar_una_busqueda_bien_formada_e_ignora_los_campos_de_mas() {
    let completa = json!({ "texto": "guía", "formatos": ["pdf"], "obligatoria": true, "desde": "2026-08-01", "hasta": "2026-12-31", "sinVer": true });
    let esperada = Busqueda {
        texto: "guía".into(),
        formatos: Some(vec![Formato::Pdf]),
        obligatoria: Some(true),
        desde: Some("2026-08-01".into()),
        hasta: Some("2026-12-31".into()),
        sin_ver: Some(true),
    };

    assert_eq!(busqueda_valida(&completa), Ok(esperada));
    assert_eq!(busqueda_valida(&json!({ "texto": "" })), Ok(con_texto("")));
    assert_eq!(busqueda_valida(&json!({ "texto": "a", "otro": "b" })), Ok(con_texto("a")));
}

#[test]
fn rechaza_una_busqueda_que_no_tiene_la_forma_esperada() {
    let invalidas = [
        json!(null),
        json!({ "texto": 3 }),
        json!({ "texto": "x".repeat(201) }),
        json!({ "texto": "", "formatos": ["exe"] }),
        json!({ "texto": "", "formatos": "pdf" }),
        json!({ "texto": "", "obligatoria": "si" }),
        json!({ "texto": "", "desde": "2026-02-31" }),
        json!({ "texto": "", "hasta": "31/12/2026" }),
        json!({ "texto": "", "hasta": "+026-12-31" }),
    ];
    for invalida in invalidas {
        assert!(busqueda_valida(&invalida).is_err(), "{invalida}");
    }
}
