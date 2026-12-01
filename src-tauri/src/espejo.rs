//! El modo espejo: Colmena (Rust) muestra los datos de la Colmena de Electron sin pedirle nada a MIeL.
//! Solo lee su carpeta: nunca escribe ni borra nada ahí, y la base desencriptada queda en memoria.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use rusqlite::{Connection, MAIN_DB, OptionalExtension};
use serde_json::{Value, json};

use crate::cifrado::{ClaveDeElectron, abrir_base, clave_de_la_base};

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorDeEspejo {
    /// No está la carpeta, o la app de Electron todavía no guardó su base.
    SinDatos,
    /// Está, pero no se puede desencriptar: es de otro usuario de Windows, está dañada o cambió a mitad de camino.
    Ilegible,
}

impl ErrorDeEspejo {
    pub fn mensaje(&self) -> &'static str {
        match self {
            ErrorDeEspejo::SinDatos => "No están los datos de la Colmena de Electron en esta PC",
            ErrorDeEspejo::Ilegible => "Los datos de la Colmena de Electron no se pueden leer",
        }
    }
}

/// La carpeta de datos de la Colmena de Electron.
pub struct Espejo {
    carpeta: PathBuf,
}

impl Espejo {
    pub fn new(carpeta: PathBuf) -> Espejo {
        Espejo { carpeta }
    }

    fn leer(&self, nombre: &str) -> Result<Vec<u8>, ErrorDeEspejo> {
        fs::read(self.carpeta.join(nombre)).map_err(|err| match err.kind() {
            ErrorKind::NotFound => ErrorDeEspejo::SinDatos,
            _ => ErrorDeEspejo::Ilegible,
        })
    }

    /// La base tal como está ahora, solo para leer. Se lee entera cada vez: la app de Electron la
    /// reemplaza en cada cambio, y también puede cambiar su clave si la anterior no se pudo leer.
    pub fn base(&self) -> Result<Connection, ErrorDeEspejo> {
        let sellada = self.leer("datos.db")?;
        let local_state = String::from_utf8(self.leer("Local State")?).map_err(|_| ErrorDeEspejo::Ilegible)?;
        let clave_electron = ClaveDeElectron::desde_local_state(&local_state).ok_or(ErrorDeEspejo::Ilegible)?;
        let texto_de_la_clave =
            clave_electron.desencriptar(&self.leer("clave-datos.bin")?).ok_or(ErrorDeEspejo::Ilegible)?;
        let clave = clave_de_la_base(&texto_de_la_clave).ok_or(ErrorDeEspejo::Ilegible)?;
        let sqlite = abrir_base(&clave, &sellada).ok_or(ErrorDeEspejo::Ilegible)?;

        let mut base = Connection::open_in_memory().map_err(|_| ErrorDeEspejo::Ilegible)?;
        base.deserialize_read_exact(MAIN_DB, sqlite.as_slice(), sqlite.len(), true)
            .map_err(|_| ErrorDeEspejo::Ilegible)?;
        Ok(base)
    }

    /// Si la app de Electron tiene credenciales guardadas. Las borra al cerrar sesión y también cuando
    /// MIeL las rechaza o bloquea la cuenta, pero en ese caso conserva los datos y su dueño (`usuario`).
    fn hay_credenciales(&self) -> bool {
        self.carpeta.join("credenciales.bin").is_file()
    }
}

/// Un valor de la tabla de ajustes (ver `SettingKey` en `src/core/db/database.ts`).
pub fn ajuste(base: &Connection, clave: &str) -> Result<Option<String>, ErrorDeEspejo> {
    base.query_row("SELECT valor FROM ajustes WHERE clave = ?", [clave], |fila| fila.get(0))
        .optional()
        .map_err(|_| ErrorDeEspejo::Ilegible)
}

/// La sesión que muestra la interfaz: la cuenta de la Colmena de Electron, con su nombre si ya llegó.
pub fn estado_de_la_sesion(espejo: &Espejo) -> Value {
    let cuenta = espejo.base().and_then(|base| Ok((ajuste(&base, "usuario")?, ajuste(&base, "nombre")?)));
    match cuenta {
        Ok((Some(usuario), nombre)) if espejo.hay_credenciales() => {
            json!({ "status": "signedIn", "usuario": usuario, "nombre": nombre })
        }
        Ok(_) => json!({ "status": "signedOut", "detalle": "La Colmena de Electron no tiene una sesión iniciada" }),
        Err(err) => json!({ "status": "signedOut", "detalle": err.mensaje() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cifrado::prueba;
    use base64::prelude::*;

    const CLAVE_ELECTRON: [u8; 32] = [5; 32];
    const CLAVE_BASE: [u8; 32] = [6; 32];

    fn carpeta(nombre: &str) -> PathBuf {
        let carpeta = std::env::temp_dir().join(format!("colmena-espejo-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        fs::create_dir_all(&carpeta).unwrap();
        carpeta
    }

    /// Una base como la de la app de Electron, con datos inventados.
    fn sqlite(ajustes: &[(&str, &str)]) -> Vec<u8> {
        let mut base = Connection::open_in_memory().unwrap();
        base.execute("CREATE TABLE ajustes (clave TEXT PRIMARY KEY, valor TEXT NOT NULL)", []).unwrap();
        for (clave, valor) in ajustes {
            base.execute("INSERT INTO ajustes (clave, valor) VALUES (?, ?)", [clave, valor]).unwrap();
        }
        base.serialize(MAIN_DB).unwrap().to_vec()
    }

    /// Escribe los archivos que deja la app de Electron con una sesión iniciada. Del de credenciales
    /// solo importa que esté: el espejo nunca lo abre.
    fn carpeta_de_electron(nombre: &str, ajustes: &[(&str, &str)]) -> PathBuf {
        let carpeta = carpeta(nombre);
        fs::write(carpeta.join("Local State"), prueba::local_state(&CLAVE_ELECTRON)).unwrap();
        let clave = BASE64_STANDARD.encode(CLAVE_BASE);
        fs::write(carpeta.join("clave-datos.bin"), prueba::safe_storage(&CLAVE_ELECTRON, clave.as_bytes())).unwrap();
        fs::write(carpeta.join("datos.db"), prueba::base(&CLAVE_BASE, &sqlite(ajustes))).unwrap();
        fs::write(carpeta.join("credenciales.bin"), prueba::safe_storage(&CLAVE_ELECTRON, b"{}")).unwrap();
        carpeta
    }

    fn contenido(carpeta: &PathBuf) -> Vec<(String, Vec<u8>)> {
        let mut archivos: Vec<_> = fs::read_dir(carpeta)
            .unwrap()
            .map(|entrada| {
                let ruta = entrada.unwrap().path();
                (ruta.file_name().unwrap().to_string_lossy().into_owned(), fs::read(&ruta).unwrap())
            })
            .collect();
        archivos.sort();
        archivos
    }

    #[test]
    fn muestra_la_cuenta_de_electron_con_su_nombre() {
        let carpeta = carpeta_de_electron("cuenta", &[("usuario", "alumna.ficcion"), ("nombre", "FICCION, ALUMNA")]);
        assert_eq!(
            estado_de_la_sesion(&Espejo::new(carpeta)),
            json!({ "status": "signedIn", "usuario": "alumna.ficcion", "nombre": "FICCION, ALUMNA" })
        );
    }

    #[test]
    fn sin_el_nombre_todavia_muestra_la_cuenta() {
        let carpeta = carpeta_de_electron("sin-nombre", &[("usuario", "alumna.ficcion")]);
        assert_eq!(
            estado_de_la_sesion(&Espejo::new(carpeta)),
            json!({ "status": "signedIn", "usuario": "alumna.ficcion", "nombre": null })
        );
    }

    #[test]
    fn sin_cuenta_en_electron_no_hay_sesion() {
        let carpeta = carpeta_de_electron("sin-cuenta", &[]);
        assert_eq!(estado_de_la_sesion(&Espejo::new(carpeta))["status"], "signedOut");
    }

    #[test]
    fn si_miel_rechazo_la_clave_no_hay_sesion_aunque_queden_los_datos() {
        let carpeta = carpeta_de_electron("rechazada", &[("usuario", "alumna.ficcion")]);
        fs::remove_file(carpeta.join("credenciales.bin")).unwrap();
        assert_eq!(estado_de_la_sesion(&Espejo::new(carpeta))["status"], "signedOut");
    }

    #[test]
    fn sin_la_carpeta_de_electron_avisa_que_no_hay_datos() {
        let espejo = Espejo::new(std::env::temp_dir().join("colmena-espejo-no-existe"));
        assert_eq!(espejo.base().err(), Some(ErrorDeEspejo::SinDatos));
        assert_eq!(estado_de_la_sesion(&espejo)["detalle"], ErrorDeEspejo::SinDatos.mensaje());
    }

    #[test]
    fn con_la_clave_de_otra_base_no_se_puede_leer() {
        let carpeta = carpeta_de_electron("otra-clave", &[("usuario", "alumna.ficcion")]);
        fs::write(carpeta.join("datos.db"), prueba::base(&[9; 32], &sqlite(&[]))).unwrap();
        assert_eq!(Espejo::new(carpeta).base().err(), Some(ErrorDeEspejo::Ilegible));
    }

    #[test]
    fn la_base_del_espejo_no_se_puede_modificar() {
        let carpeta = carpeta_de_electron("solo-lectura", &[("usuario", "alumna.ficcion")]);
        let base = Espejo::new(carpeta).base().unwrap();
        assert!(base.execute("DELETE FROM ajustes", []).is_err());
    }

    #[test]
    fn leer_no_cambia_nada_en_la_carpeta_de_electron() {
        let carpeta = carpeta_de_electron("intacta", &[("usuario", "alumna.ficcion")]);
        let antes = contenido(&carpeta);
        let espejo = Espejo::new(carpeta.clone());
        estado_de_la_sesion(&espejo);
        espejo.base().unwrap();
        assert_eq!(contenido(&carpeta), antes);
    }
}
