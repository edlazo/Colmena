//! Los datos locales que pertenecen a una cuenta de MIeL (lo descargado y los recordatorios), como
//! `AccountData` y `DatabaseAccountData` de la app de Electron.

use std::sync::{Arc, Mutex};

use crate::base::{Base, ErrorDeBase, NOMBRE, USUARIO};

pub trait DatosDeLaCuenta: Send + Sync {
    /// Deja los datos a nombre de `usuario`. Si eran de otra cuenta, los borra antes.
    fn reclamar(&self, usuario: &str) -> Result<(), ErrorDeBase>;
    fn borrar(&self) -> Result<(), ErrorDeBase>;
    /// El nombre de la persona como lo muestra MIeL, si ya se leyó.
    fn nombre(&self) -> Option<String>;
}

/// Los datos de la cuenta en la base propia de Colmena (Rust).
pub struct DatosEnLaBase(pub Arc<Mutex<Base>>);

impl DatosEnLaBase {
    /// Si reclamarlos para `usuario` los borra: son de otra cuenta o no tienen dueño.
    pub fn es_de_otra_cuenta(&self, usuario: &str) -> Result<bool, ErrorDeBase> {
        Ok(!self.0.lock().unwrap().ajuste(USUARIO)?.is_some_and(|dueno| misma_cuenta(&dueno, usuario)))
    }
}

impl DatosDeLaCuenta for DatosEnLaBase {
    fn reclamar(&self, usuario: &str) -> Result<(), ErrorDeBase> {
        if !self.es_de_otra_cuenta(usuario)? {
            return Ok(());
        }
        let mut base = self.0.lock().unwrap();
        // Los mensajes y foros de una cuenta no tienen que quedar a la vista de otra. Datos sin dueño
        // también se borran: solo pueden ser restos de una cuenta que ya cerró sesión.
        base.borrar_todo()?;
        base.escribir(|tx| tx.execute("INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)", [USUARIO, usuario]))?;
        Ok(())
    }

    fn borrar(&self) -> Result<(), ErrorDeBase> {
        self.0.lock().unwrap().borrar_todo()
    }

    fn nombre(&self) -> Option<String> {
        self.0.lock().unwrap().ajuste(NOMBRE).ok().flatten()
    }
}

/// El mismo usuario sin importar mayúsculas ni espacios.
fn misma_cuenta(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::DateTime;

    use super::*;
    use crate::cifrado::clave_nueva;

    fn datos(nombre: &str) -> (DatosEnLaBase, Arc<Mutex<Base>>) {
        let carpeta = std::env::temp_dir().join(format!("colmena-cuenta-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        let reloj = Arc::new(|| DateTime::parse_from_rfc3339("2026-10-13T12:00:00.000Z").unwrap());
        let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), reloj).unwrap()));
        (DatosEnLaBase(base.clone()), base)
    }

    fn anotar(base: &Arc<Mutex<Base>>, clave: &str, valor: &str) {
        base.lock().unwrap().escribir(|tx| tx.execute("INSERT OR REPLACE INTO ajustes VALUES (?, ?)", [clave, valor])).unwrap();
    }

    fn ajuste(base: &Arc<Mutex<Base>>, clave: &str) -> Option<String> {
        base.lock().unwrap().ajuste(clave).unwrap()
    }

    #[test]
    fn una_base_sin_dueno_se_vacia_antes_de_quedar_a_nombre_de_la_primera_cuenta() {
        let (datos, base) = datos("sin-dueno");
        anotar(&base, "nota", "sin dueño");

        datos.reclamar("alumno").unwrap();

        assert_eq!(ajuste(&base, USUARIO).as_deref(), Some("alumno"));
        assert_eq!(ajuste(&base, "nota"), None);
    }

    #[test]
    fn la_misma_cuenta_conserva_sus_datos_sin_importar_mayusculas() {
        let (datos, base) = datos("misma");
        datos.reclamar("alumno").unwrap();
        anotar(&base, "nota", "mía");

        datos.reclamar("ALUMNO ").unwrap();

        assert_eq!(ajuste(&base, "nota").as_deref(), Some("mía"));
    }

    #[test]
    fn otra_cuenta_empieza_con_la_base_vacia() {
        let (datos, base) = datos("otra");
        datos.reclamar("alumno").unwrap();
        anotar(&base, "nota", "mía");

        datos.reclamar("otra").unwrap();

        assert_eq!(ajuste(&base, USUARIO).as_deref(), Some("otra"));
        assert_eq!(ajuste(&base, "nota"), None);
    }

    #[test]
    fn avisa_antes_si_reclamarlos_los_borra_para_borrar_tambien_el_material() {
        let (datos, _) = datos("de-otra");
        assert!(datos.es_de_otra_cuenta("alumno").unwrap());

        datos.reclamar("alumno").unwrap();

        assert!(!datos.es_de_otra_cuenta(" Alumno").unwrap());
        assert!(datos.es_de_otra_cuenta("otra").unwrap());
    }

    #[test]
    fn borrar_borra_tambien_de_quien_eran_y_el_nombre_sale_de_la_base() {
        let (datos, base) = datos("borrar");
        datos.reclamar("alumno").unwrap();
        anotar(&base, NOMBRE, "PRUEBA, ALUMNO");
        assert_eq!(datos.nombre().as_deref(), Some("PRUEBA, ALUMNO"));

        datos.borrar().unwrap();

        assert_eq!(ajuste(&base, USUARIO), None);
        assert_eq!(datos.nombre(), None);
    }
}
