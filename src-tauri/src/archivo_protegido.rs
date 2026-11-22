//! Un archivo de Colmena (Rust) protegido con la protección de datos de Windows (DPAPI): solo lo puede
//! abrir el mismo usuario de Windows que lo escribió. Es lo que en la app de Electron hace `EncryptedFile`.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::cifrado::dpapi;

pub struct ArchivoProtegido {
    ruta: PathBuf,
}

impl ArchivoProtegido {
    pub fn new(ruta: PathBuf) -> ArchivoProtegido {
        ArchivoProtegido { ruta }
    }

    /// `None` si el archivo no está o no se puede desproteger.
    pub fn leer(&self) -> Option<Vec<u8>> {
        dpapi::desproteger(&fs::read(&self.ruta).ok()?)
    }

    pub fn escribir(&self, datos: &[u8]) -> io::Result<()> {
        let protegido = dpapi::proteger(datos)
            .ok_or_else(|| io::Error::other("La protección de Windows no está disponible; no se guarda nada sin encriptar"))?;
        if let Some(carpeta) = self.ruta.parent() {
            fs::create_dir_all(carpeta)?;
        }
        // Se escribe aparte y se renombra para no dejar un archivo a medias si la app se cierra.
        let aparte = self.ruta.with_extension("tmp");
        fs::write(&aparte, protegido)?;
        fs::rename(&aparte, &self.ruta)
    }

    pub fn borrar(&self) -> io::Result<()> {
        match fs::remove_file(&self.ruta) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
pub fn de_prueba(nombre: &str) -> (ArchivoProtegido, PathBuf) {
    let carpeta = std::env::temp_dir().join(format!("colmena-protegido-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let ruta = carpeta.join("datos.bin");
    (ArchivoProtegido::new(ruta.clone()), ruta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_y_lee_lo_mismo_sin_dejarlo_a_la_vista() {
        let (archivo, ruta) = de_prueba("ida-y-vuelta");
        archivo.escribir(b"cookie secreta").unwrap();

        assert_eq!(archivo.leer().as_deref(), Some(&b"cookie secreta"[..]));
        let en_disco = fs::read(&ruta).unwrap();
        assert!(!en_disco.windows(7).any(|w| w == b"secreta"));
        assert!(!ruta.with_extension("tmp").exists());
    }

    #[test]
    fn sin_archivo_o_con_uno_que_no_es_de_windows_no_hay_nada() {
        let (archivo, ruta) = de_prueba("ilegible");
        assert_eq!(archivo.leer(), None);
        fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        fs::write(&ruta, b"no protegido").unwrap();
        assert_eq!(archivo.leer(), None);
    }

    #[test]
    fn borrar_lo_saca_y_borrar_sin_archivo_no_falla() {
        let (archivo, ruta) = de_prueba("borrar");
        archivo.escribir(b"x").unwrap();
        archivo.borrar().unwrap();
        assert!(!ruta.exists());
        archivo.borrar().unwrap();
    }
}
