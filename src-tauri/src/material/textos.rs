//! El texto de los PDF bajados, para la búsqueda. En Electron lo saca `MaterialDownloader` con PDF.js; acá lo saca la
//! ventana con el mismo PDF.js: pide los PDF que no lo tienen, los lee por el protocolo del visor y manda el texto.
//! Va en su propia carpeta, no al lado del material.

use std::sync::{Arc, Mutex};

use chrono::NaiveDate;
use serde::Serialize;

use super::abrir::direccion_del_visor;
use super::bajador::VERSION;
use super::{formato, nombre_del_archivo, nombre_del_texto, Archivos, Formato};
use crate::base::{Base, ErrorDeBase};
use crate::paginas::TipoDeElemento;

/// El `devUrl` de `tauri.conf.json`.
const SERVIDOR_DE_LA_INTERFAZ: &str = "http://localhost:5174";

/// Si la ventana que pide un PDF por el protocolo del visor es la de Colmena: `http://tauri.localhost`, o en
/// desarrollo el servidor de la interfaz en esta PC. Solo a ella se le deja leerlo, para sacarle el texto.
pub fn es_la_ventana(origen: &str, desarrollo: bool) -> bool {
    origen == "http://tauri.localhost" || (desarrollo && origen == SERVIDOR_DE_LA_INTERFAZ)
}

/// Si tiene la forma de una versión ("subida|bytes"): una fecha y un tamaño, que puede faltar.
pub fn version_valida(version: &str) -> bool {
    version.split_once('|').is_some_and(|(subida, bytes)| {
        subida.len() == 10
            && NaiveDate::parse_from_str(subida, "%Y-%m-%d").is_ok()
            && bytes.len() <= 15
            && bytes.bytes().all(|b| b.is_ascii_digit())
    })
}

/// Lo más largo que se acepta de la ventana: de sobra para el texto de un PDF de 40 MB.
pub const MAX_TEXTO: usize = 32 * 1024 * 1024;

/// Un PDF bajado que todavía no tiene su texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfSinTexto {
    pub comision_id: String,
    pub id: String,
    /// La versión bajada ("subida|bytes"): el texto se guarda solo si sigue siendo esa.
    pub version: String,
    /// Dónde lo lee la ventana.
    pub url: String,
}

pub struct TextosDelMaterial {
    base: Arc<Mutex<Base>>,
    textos: Archivos,
}

impl TextosDelMaterial {
    pub fn new(base: Arc<Mutex<Base>>, textos: Archivos) -> TextosDelMaterial {
        TextosDelMaterial { base, textos }
    }

    /// Los PDF bajados que no tienen su texto: los recién bajados, o los que no se pudieron guardar.
    pub fn sin_texto(&self) -> Result<Vec<PdfSinTexto>, ErrorDeBase> {
        let guardados = self.textos.lista().unwrap_or_default();
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(&format!(
            "SELECT m.comision_id, m.id, m.archivo, m.bajado_de
             FROM material m JOIN comisiones c ON c.id = m.comision_id
             WHERE m.tipo = 'archivo' AND m.bajado_de = {VERSION}
             ORDER BY c.orden, m.orden"
        ))?;
        let filas: Vec<(String, String, Option<String>, String)> =
            consulta.query_map([], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        let sin_texto = filas
            .into_iter()
            .filter(|(comision_id, id, archivo, _)| {
                let texto = nombre_del_texto(&nombre_del_archivo(id, archivo.as_deref()));
                formato(&TipoDeElemento::Archivo, archivo.as_deref()) == Formato::Pdf && !guardados.get(comision_id).is_some_and(|n| n.contains(&texto))
            })
            .map(|(comision_id, id, _, version)| {
                let url = direccion_del_visor(&comision_id, &id);
                PdfSinTexto { comision_id, id, version, url }
            })
            .collect();
        Ok(sin_texto)
    }

    /// Guarda el texto que sacó la ventana. Uno roto o protegido llega vacío: no aparece al buscar por su contenido,
    /// y no se vuelve a intentar. Si mientras tanto se bajó otra versión o se borró, no se guarda: devuelve `false`.
    pub fn guardar(&self, comision_id: &str, id: &str, version: &str, texto: &str) -> Result<bool, String> {
        let archivo: Option<Option<String>> = {
            let base = self.base.lock().unwrap();
            base.conexion()
                .query_row(
                    &format!("SELECT m.archivo FROM material m WHERE m.comision_id = ? AND m.id = ? AND m.tipo = 'archivo' AND m.bajado_de = ? AND {VERSION} = ?"),
                    [comision_id, id, version, version],
                    |f| f.get(0),
                )
                .ok()
        };
        let Some(archivo) = archivo.filter(|a| formato(&TipoDeElemento::Archivo, a.as_deref()) == Formato::Pdf) else { return Ok(false) };
        let nombre = nombre_del_texto(&nombre_del_archivo(id, archivo.as_deref()));
        self.textos.escribir(comision_id, &nombre, texto.as_bytes()).map_err(|err| format!("No se pudo guardar el texto del PDF: {err}"))?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::DateTime;

    use super::*;
    use crate::base::Reloj;
    use crate::cifrado::clave_nueva;
    use crate::guardado::Guardado;
    use crate::paginas::{CarpetaMaterial, Comision, ElementoMaterial, SeccionMaterial, SinLeer};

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

    fn prueba(nombre: &str) -> (TextosDelMaterial, Arc<Mutex<Base>>, std::path::PathBuf) {
        let raiz = std::env::temp_dir().join(format!("colmena-textos-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let reloj: Reloj = Arc::new(|| DateTime::parse_from_rfc3339("2026-10-28T12:00:00.000Z").unwrap());
        let base = Arc::new(Mutex::new(Base::abrir(raiz.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
        let guardado = Guardado::new(base.clone(), reloj);
        let sin_leer = SinLeer { mensajes: 0, foro: 0 };
        let comision = Comision { id: "1001".into(), nombre: "Álgebra".into(), codigo: "2001".into(), comision: "01".into(), rol: "Alumno/a".into(), sin_leer };
        guardado.guardar_comisiones(&[comision], None).unwrap();
        let elementos = vec![archivo("1", "guia.pdf"), archivo("2", "apunte.docx"), archivo("3", "clase.pdf"), archivo("4", "sin-bajar.pdf")];
        let seccion = SeccionMaterial { nombre: "Clase 1".into(), descripcion: None, elementos };
        guardado.guardar_material("1001", &[CarpetaMaterial { nombre: "Unidad 1".into(), descripcion: None, secciones: vec![seccion] }]).unwrap();
        base.lock()
            .unwrap()
            .escribir(|tx| tx.execute_batch("UPDATE material SET bajado_de = subida || '|' || bytes WHERE id IN ('1', '2', '3')"))
            .unwrap();
        (TextosDelMaterial::new(base.clone(), Archivos::new(raiz.join("material-texto"))), base, raiz)
    }

    fn ids(textos: &TextosDelMaterial) -> Vec<String> {
        textos.sin_texto().unwrap().into_iter().map(|p| p.id).collect()
    }

    #[test]
    fn solo_la_ventana_de_colmena_puede_leer_los_pdf_para_sacarles_el_texto() {
        assert!(es_la_ventana("http://tauri.localhost", false));
        assert!(es_la_ventana("http://localhost:5174", true));
        assert!(!es_la_ventana("http://localhost:5174", false));
        for otro in ["https://example.com", "http://localhost:5174.example.com", "http://localhost:8080", "http://localhost:", "null", ""] {
            assert!(!es_la_ventana(otro, true), "{otro}");
        }
    }

    #[test]
    fn el_servidor_de_la_interfaz_es_el_de_la_configuracion() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        assert_eq!(conf["build"]["devUrl"], SERVIDOR_DE_LA_INTERFAZ);
    }

    #[test]
    fn una_version_es_una_fecha_y_un_tamano() {
        assert!(version_valida("2026-08-10|1024"));
        assert!(version_valida("2026-08-10|"));
        for otra in ["", "2026-08-10", "2026-02-30|1", "2026-8-1|1", "|1024", "2026-08-10|-1", "2026-08-10|1|2", "2026-08-10|1234567890123456"] {
            assert!(!version_valida(otra), "{otra}");
        }
    }

    #[test]
    fn pide_el_texto_de_los_pdf_bajados_que_no_lo_tienen_una_sola_vez() {
        let (textos, _, raiz) = prueba("pide");
        let pendientes = textos.sin_texto().unwrap();
        assert_eq!(ids(&textos), ["1", "3"]);
        assert_eq!(
            pendientes[0],
            PdfSinTexto {
                comision_id: "1001".into(),
                id: "1".into(),
                version: "2026-08-10|1024".into(),
                url: "http://colmena-material.localhost/archivo/1001/1".into()
            }
        );

        assert!(textos.guardar("1001", "1", "2026-08-10|1024", "El teorema de Pitágoras").unwrap());
        // Uno roto o protegido llega vacío, y tampoco se vuelve a pedir.
        assert!(textos.guardar("1001", "3", "2026-08-10|1024", "").unwrap());

        assert!(ids(&textos).is_empty());
        assert_eq!(fs::read_to_string(raiz.join("material-texto/1001/1-guia.pdf.txt")).unwrap(), "El teorema de Pitágoras");
    }

    #[test]
    fn no_guarda_el_texto_de_otra_version_ni_de_lo_que_no_es_un_pdf_bajado() {
        let (textos, base, raiz) = prueba("version");
        base.lock().unwrap().escribir(|tx| tx.execute_batch("UPDATE material SET subida = '2026-10-01' WHERE id = '1'")).unwrap();

        assert!(!textos.guardar("1001", "1", "2026-08-10|1024", "versión anterior").unwrap());
        assert!(!textos.guardar("1001", "2", "2026-08-10|1024", "un Word").unwrap());
        assert!(!textos.guardar("1001", "4", "2026-08-10|1024", "sin bajar").unwrap());
        assert!(!textos.guardar("1001", "99", "2026-08-10|1024", "no está").unwrap());
        assert!(!raiz.join("material-texto").exists());
    }
}
