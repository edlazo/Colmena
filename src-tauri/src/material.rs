//! El material de las materias que se siguen, en la PC: los nombres de los archivos (`names.ts`), el formato de
//! cada elemento (`formatOf` de `material-service.ts`) y la carpeta donde se guardan (`DiskMaterialFiles`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::materias::es_id_de_miel;
use crate::paginas::TipoDeElemento;

pub mod abrir;
pub mod bajada;
pub mod bajador;
pub mod en_la_app;
pub mod pantalla;
pub mod textos;

/// El texto de un PDF, para la búsqueda: con el nombre del archivo, en la carpeta de los textos.
pub fn nombre_del_texto(nombre: &str) -> String {
    format!("{nombre}.txt")
}

/// Cuántos caracteres del nombre de MIeL quedan, contados en UTF-16 como en JavaScript.
const LARGO_DEL_NOMBRE: usize = 120;

/// Nombre en la PC: el número de MIeL, único en la comisión, y el nombre del archivo sin lo que Windows no
/// acepta. Se recorta por el principio para no perder la extensión.
pub fn nombre_del_archivo(id: &str, archivo: Option<&str>) -> String {
    let limpio: String =
        archivo.unwrap_or("").chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f') { '_' } else { c }).collect();
    let limpio = limpio.trim_end_matches(['.', ' ']);
    // Los últimos caracteres que entran; uno que no entra entero queda afuera.
    let mut largo = 0;
    let desde = limpio
        .char_indices()
        .rev()
        .take_while(|(_, c)| {
            largo += c.len_utf16();
            largo <= LARGO_DEL_NOMBRE
        })
        .last()
        .map_or(limpio.len(), |(i, _)| i);
    let recortado = &limpio[desde..];
    format!("{id}-{}", if recortado.is_empty() { "archivo" } else { recortado })
}

/// El tipo de un elemento como está en la base. Uno desconocido cuenta como archivo.
pub fn tipo_guardado(tipo: &str) -> TipoDeElemento {
    match tipo {
        "link" => TipoDeElemento::Link,
        "video" => TipoDeElemento::Video,
        _ => TipoDeElemento::Archivo,
    }
}

/// Cómo se muestra y se abre un elemento del material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Formato {
    Pdf,
    Imagen,
    Documento,
    Presentacion,
    Planilla,
    Comprimido,
    Otro,
    Link,
    Video,
}

/// El formato sale de la extensión. Un SVG queda como `otro`: puede traer código y no va al visor.
pub fn formato(tipo: &TipoDeElemento, archivo: Option<&str>) -> Formato {
    match tipo {
        TipoDeElemento::Link => return Formato::Link,
        TipoDeElemento::Video => return Formato::Video,
        TipoDeElemento::Archivo => {}
    }
    let extension = archivo
        .and_then(|a| a.rsplit_once('.'))
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match extension.as_str() {
        "pdf" => Formato::Pdf,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Formato::Imagen,
        "doc" | "docx" | "odt" | "rtf" | "txt" => Formato::Documento,
        "ppt" | "pptx" | "pps" | "ppsx" | "odp" => Formato::Presentacion,
        "xls" | "xlsx" | "ods" | "csv" => Formato::Planilla,
        "zip" | "rar" | "7z" => Formato::Comprimido,
        _ => Formato::Otro,
    }
}

/// Lo que se escribe mientras se baja: hasta que termina, el archivo no aparece con su nombre.
const A_MEDIAS: &str = ".part";

/// Una carpeta del material en la PC: `<raíz>/<comisión>/<archivo>`. Nada se escribe ni se borra fuera de ella.
#[derive(Clone)]
pub struct Archivos {
    raiz: PathBuf,
}

impl Archivos {
    pub fn new(raiz: PathBuf) -> Archivos {
        Archivos { raiz }
    }

    /// Guarda el archivo entero: se escribe aparte y se renombra al final, así un corte a la mitad no deja un
    /// archivo roto con su nombre.
    pub fn escribir(&self, comision_id: &str, nombre: &str, bytes: &[u8]) -> io::Result<()> {
        let destino = self.archivo(comision_id, nombre)?;
        fs::create_dir_all(self.carpeta(comision_id)?)?;
        let mut a_medias = destino.clone().into_os_string();
        a_medias.push(A_MEDIAS);
        let a_medias = PathBuf::from(a_medias);
        fs::write(&a_medias, bytes)?;
        marcar_como_de_internet(&a_medias)?;
        fs::rename(&a_medias, &destino)
    }

    /// Lo guardado, por comisión, en orden. Incluye lo que quedó a medio escribir, para que la limpieza lo borre.
    pub fn lista(&self) -> io::Result<BTreeMap<String, Vec<String>>> {
        let mut lista = BTreeMap::new();
        let carpetas = match fs::read_dir(&self.raiz) {
            Ok(carpetas) => carpetas,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(lista),
            Err(err) => return Err(err),
        };
        for carpeta in carpetas {
            let carpeta = carpeta?;
            let Some(comision_id) = carpeta.file_name().to_str().map(str::to_string) else { continue };
            if !carpeta.file_type()?.is_dir() || !es_id_de_miel(&comision_id) {
                continue;
            }
            let mut nombres = vec![];
            for archivo in fs::read_dir(carpeta.path())? {
                if let Some(nombre) = archivo?.file_name().to_str() {
                    nombres.push(nombre.to_string());
                }
            }
            nombres.sort();
            lista.insert(comision_id, nombres);
        }
        Ok(lista)
    }

    /// Borra un archivo, o sin `nombre` la carpeta entera de la comisión. Lo que no está no es un error.
    pub fn borrar(&self, comision_id: &str, nombre: Option<&str>) -> io::Result<()> {
        let resultado = match nombre {
            Some(nombre) => fs::remove_file(self.archivo(comision_id, nombre)?),
            None => fs::remove_dir_all(self.carpeta(comision_id)?),
        };
        match resultado {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            otro => otro,
        }
    }

    /// Dónde está un archivo en la PC.
    pub fn ruta(&self, comision_id: &str, nombre: &str) -> io::Result<PathBuf> {
        self.archivo(comision_id, nombre)
    }

    /// Dónde está la carpeta de una comisión.
    pub fn carpeta(&self, comision_id: &str) -> io::Result<PathBuf> {
        if !es_id_de_miel(comision_id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Comisión inválida"));
        }
        Ok(self.raiz.join(comision_id))
    }

    fn archivo(&self, comision_id: &str, nombre: &str) -> io::Result<PathBuf> {
        // Un solo nombre, sin carpetas ni unidades, y que no sea `.` ni `..` ni algo escondido.
        if nombre.is_empty() || nombre.starts_with('.') || nombre.contains(['/', '\\', ':']) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Nombre de archivo inválido"));
        }
        Ok(self.carpeta(comision_id)?.join(nombre))
    }
}

/// Marca de internet: sin ella, Office abriría un documento con macros sin la Vista protegida.
#[cfg(windows)]
fn marcar_como_de_internet(archivo: &Path) -> io::Result<()> {
    let mut marca = archivo.as_os_str().to_owned();
    marca.push(":Zone.Identifier");
    fs::write(marca, "[ZoneTransfer]\r\nZoneId=3\r\n")
}

#[cfg(not(windows))]
fn marcar_como_de_internet(_archivo: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests;
