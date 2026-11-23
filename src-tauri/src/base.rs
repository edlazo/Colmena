//! La base propia de Colmena (Rust), como `AppDatabase` (`src/core/db/database.ts`): SQLite en memoria
//! que se guarda en disco como un único archivo encriptado completo, con el mismo formato que
//! `datos.db` de la app de Electron. En disco nunca hay nada sin encriptar.

mod migraciones;

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::prelude::*;
use chrono::{DateTime, FixedOffset, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, MAIN_DB};

use crate::archivo_protegido::ArchivoProtegido;
use crate::cifrado::{abrir_base, clave_de_la_base, clave_nueva, sellar_base};
use crate::panel::iso;
use migraciones::MIGRACIONES;

/// Momento en que se creó la base: la primera sincronización trae solo lo posterior.
pub const INSTALADA_EL: &str = "instalada_el";
/// Usuario de MIeL al que pertenecen los datos.
pub const USUARIO: &str = "usuario";
/// Nombre de la persona como lo muestra MIeL ("APELLIDO, NOMBRES"), para mostrarlo en vez del usuario.
pub const NOMBRE: &str = "nombre";

pub type Reloj = Arc<dyn Fn() -> DateTime<FixedOffset> + Send + Sync>;

#[derive(Debug)]
pub enum ErrorDeBase {
    /// El archivo no se puede abrir: está dañado, fue modificado o la clave no es la suya.
    Ilegible,
    MasNueva,
    Sqlite(rusqlite::Error),
    Io(io::Error),
}

impl fmt::Display for ErrorDeBase {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ErrorDeBase::Ilegible => write!(f, "Los datos guardados no se pueden leer"),
            ErrorDeBase::MasNueva => write!(f, "La base de datos fue creada por una versión más nueva de la app"),
            ErrorDeBase::Sqlite(err) => write!(f, "Error de la base de datos: {err}"),
            ErrorDeBase::Io(err) => write!(f, "No se pudo guardar la base de datos: {err}"),
        }
    }
}

impl std::error::Error for ErrorDeBase {}

impl From<rusqlite::Error> for ErrorDeBase {
    fn from(err: rusqlite::Error) -> Self {
        ErrorDeBase::Sqlite(err)
    }
}

impl From<io::Error> for ErrorDeBase {
    fn from(err: io::Error) -> Self {
        ErrorDeBase::Io(err)
    }
}

pub struct Base {
    conexion: Connection,
    archivo: PathBuf,
    clave: [u8; 32],
    reloj: Reloj,
}

impl Base {
    /// Abre la base guardada en `archivo`, o crea una vacía si no hay ninguna. Es un error
    /// `Ilegible` si el archivo no se puede desencriptar con esta clave.
    pub fn abrir(archivo: PathBuf, clave: [u8; 32], reloj: Reloj) -> Result<Base, ErrorDeBase> {
        let sqlite = match fs::read(&archivo) {
            Ok(sellada) => Some(abrir_base(&clave, &sellada).ok_or(ErrorDeBase::Ilegible)?),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(err.into()),
        };
        let mut base = Base { conexion: Connection::open_in_memory()?, archivo, clave, reloj };
        base.cargar(sqlite)?;
        Ok(base)
    }

    /// Para leer. Los cambios van por `escribir`, que los guarda en disco.
    pub fn conexion(&self) -> &Connection {
        &self.conexion
    }

    /// Un valor de la tabla de ajustes.
    pub fn ajuste(&self, clave: &str) -> rusqlite::Result<Option<String>> {
        self.conexion.query_row("SELECT valor FROM ajustes WHERE clave = ?", [clave], |fila| fila.get(0)).optional()
    }

    /// Aplica los cambios en una transacción y los guarda en disco antes de terminar. Si `cambio` falla,
    /// no queda ningún cambio, ni en memoria ni en disco.
    pub fn escribir<T>(&mut self, cambio: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Result<T, ErrorDeBase> {
        let transaccion = self.conexion.transaction()?;
        // Si `cambio` falla, la transacción se descarta al soltarla.
        let resultado = cambio(&transaccion)?;
        transaccion.commit()?;
        self.guardar()?;
        Ok(resultado)
    }

    /// Borra todos los datos y deja una base nueva, como recién instalada.
    pub fn borrar_todo(&mut self) -> Result<(), ErrorDeBase> {
        self.cargar(None)
    }

    fn cargar(&mut self, sqlite: Option<Vec<u8>>) -> Result<(), ErrorDeBase> {
        let mut conexion = Connection::open_in_memory()?;
        // Una base vacía puede guardarse sin ningún byte: es lo mismo que una nueva.
        if let Some(bytes) = sqlite.as_ref().filter(|bytes| !bytes.is_empty()) {
            conexion.deserialize_read_exact(MAIN_DB, bytes.as_slice(), bytes.len(), false)?;
        }
        conexion.execute_batch("PRAGMA foreign_keys = ON")?;
        let migrada = migrar(&mut conexion)?;
        self.conexion = conexion;
        let estampada = self.estampar_la_instalacion()?;
        if sqlite.is_none() || migrada || estampada {
            self.guardar()?;
        }
        Ok(())
    }

    fn estampar_la_instalacion(&self) -> rusqlite::Result<bool> {
        if self.ajuste(INSTALADA_EL)?.is_some() {
            return Ok(false);
        }
        self.conexion.execute("INSERT INTO ajustes (clave, valor) VALUES (?, ?)", [INSTALADA_EL, &iso((self.reloj)())])?;
        Ok(true)
    }

    fn guardar(&mut self) -> Result<(), ErrorDeBase> {
        let sellada = sellar_base(&self.clave, &self.conexion.serialize(MAIN_DB)?);
        if let Some(carpeta) = self.archivo.parent() {
            fs::create_dir_all(carpeta)?;
        }
        // Se escribe aparte y se renombra para no dejar un archivo a medias si la app se cierra.
        let aparte = self.archivo.with_extension("tmp");
        fs::write(&aparte, sellada)?;
        fs::rename(&aparte, &self.archivo)?;
        Ok(())
    }
}

/// Lleva la base al esquema actual. `true` si aplicó alguna migración.
fn migrar(conexion: &mut Connection) -> Result<bool, ErrorDeBase> {
    let actual = conexion.query_row("PRAGMA user_version", [], |fila| fila.get::<_, i64>(0))? as usize;
    if actual > MIGRACIONES.len() {
        return Err(ErrorDeBase::MasNueva);
    }
    for (i, migracion) in MIGRACIONES.iter().enumerate().skip(actual) {
        let transaccion = conexion.transaction()?;
        transaccion.execute_batch(migracion)?;
        transaccion.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        transaccion.commit()?;
    }
    Ok(actual < MIGRACIONES.len())
}

/// Abre la base de la carpeta de datos, como `openAppDatabase`. Si la clave o el archivo no se pueden
/// leer, aparta el archivo viejo sin borrarlo y empieza con una base vacía.
pub fn abrir_la_base(carpeta: &Path, reloj: Reloj) -> Result<Base, ErrorDeBase> {
    let archivo = carpeta.join("datos.db");
    let archivo_de_la_clave = ArchivoProtegido::new(carpeta.join("clave-datos.bin"));
    let clave = match archivo_de_la_clave.leer().and_then(|texto| clave_de_la_base(&texto)) {
        Some(clave) => clave,
        None => {
            // Sin su clave, una base guardada no se puede abrir.
            apartar(&archivo)?;
            let clave = clave_nueva();
            archivo_de_la_clave.escribir(BASE64_STANDARD.encode(clave).as_bytes())?;
            clave
        }
    };
    match Base::abrir(archivo.clone(), clave, reloj.clone()) {
        Err(ErrorDeBase::Ilegible) => {
            apartar(&archivo)?;
            Base::abrir(archivo, clave, reloj)
        }
        abierta => abierta,
    }
}

/// Aparta un archivo que no se puede leer, sin borrarlo.
fn apartar(archivo: &Path) -> io::Result<()> {
    let sello = iso(Utc::now().fixed_offset()).replace([':', '.'], "-");
    let mut destino = archivo.as_os_str().to_owned();
    destino.push(format!(".ilegible-{sello}"));
    match fs::rename(archivo, destino) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
