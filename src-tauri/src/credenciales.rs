//! El usuario y la contraseña guardados, protegidos por Windows: nunca en texto plano. Con el mismo
//! formato que `FileCredentialStore` de la app de Electron.

use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::archivo_protegido::ArchivoProtegido;

/// A qué MIeL se entra: el de la carrera o el del curso de ingreso (mielingreso.unlam.edu.ar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sitio {
    Miel,
    Ingreso,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Credenciales {
    pub usuario: String,
    pub clave: String,
    pub sitio: Sitio,
}

pub struct ArchivoDeCredenciales(pub ArchivoProtegido);

impl ArchivoDeCredenciales {
    /// `None` si no hay nada guardado o no se entiende: un archivo ilegible equivale a no tener credenciales.
    pub fn cargar(&self) -> Option<Credenciales> {
        let datos: Value = serde_json::from_slice(&self.0.leer()?).ok()?;
        Some(Credenciales {
            usuario: datos.get("usuario")?.as_str()?.to_string(),
            clave: datos.get("clave")?.as_str()?.to_string(),
            // Las guardadas antes de poder elegir el sitio son del MIeL de la carrera.
            sitio: if datos.get("sitio").and_then(Value::as_str) == Some("ingreso") { Sitio::Ingreso } else { Sitio::Miel },
        })
    }

    pub fn guardar(&self, credenciales: &Credenciales) -> io::Result<()> {
        self.0.escribir(&serde_json::to_vec(credenciales)?)
    }

    pub fn borrar(&self) -> io::Result<()> {
        self.0.borrar()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archivo_protegido::de_prueba;

    #[test]
    fn guarda_y_carga_lo_mismo_sin_dejar_la_clave_a_la_vista() {
        let (archivo, ruta) = de_prueba("credenciales");
        let archivo = ArchivoDeCredenciales(archivo);
        let credenciales = Credenciales { usuario: "alumno".into(), clave: "secreta".into(), sitio: Sitio::Ingreso };

        archivo.guardar(&credenciales).unwrap();

        assert_eq!(archivo.cargar(), Some(credenciales));
        assert!(!String::from_utf8_lossy(&std::fs::read(&ruta).unwrap()).contains("secreta"));
        archivo.borrar().unwrap();
        assert_eq!(archivo.cargar(), None);
    }

    #[test]
    fn lee_el_formato_de_electron_y_las_guardadas_antes_del_sitio_son_del_miel_de_la_carrera() {
        let (protegido, _) = de_prueba("credenciales-viejas");
        protegido.escribir(br#"{"usuario":"alumno","clave":"secreta"}"#).unwrap();
        let archivo = ArchivoDeCredenciales(protegido);

        assert_eq!(archivo.cargar().map(|c| c.sitio), Some(Sitio::Miel));
        let json = serde_json::to_value(Credenciales { usuario: "a".into(), clave: "b".into(), sitio: Sitio::Ingreso }).unwrap();
        assert_eq!(json, serde_json::json!({ "usuario": "a", "clave": "b", "sitio": "ingreso" }));
    }

    #[test]
    fn un_archivo_que_no_se_entiende_es_como_no_tener_credenciales() {
        for contenido in [&b"no es json"[..], br#"{"usuario":"alumno"}"#, br#"{"usuario":1,"clave":"x"}"#] {
            let (protegido, _) = de_prueba("credenciales-rotas");
            protegido.escribir(contenido).unwrap();
            assert_eq!(ArchivoDeCredenciales(protegido).cargar(), None);
        }
    }
}
