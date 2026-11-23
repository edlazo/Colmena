//! Avisa a la interfaz cuando cambian los datos de la Colmena de Electron, para que los vuelva a pedir.
//! La app de Electron reemplaza `datos.db` entero en cada cambio: alcanza con mirar cuándo se escribió
//! y cuánto ocupa, sin abrirlo. Lo mismo con `credenciales.bin`, que cambia la sesión sin tocar la base
//! (por ejemplo, cuando MIeL rechaza la clave).

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Emitter, Manager};

use crate::espejo::{Espejo, estado_de_la_sesion};

/// Cada cuánto se mira el archivo. Leer sus datos del disco no cuesta nada.
const CADA: Duration = Duration::from_secs(2);

/// Una versión de un archivo; `None` si no está (por ejemplo, después de cerrar sesión en Electron).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firma {
    escrito: SystemTime,
    largo: u64,
}

pub fn firma(archivo: &Path) -> Option<Firma> {
    let datos = fs::metadata(archivo).ok()?;
    Some(Firma { escrito: datos.modified().ok()?, largo: datos.len() })
}

/// Recuerda la última versión vista y dice si la nueva es otra.
pub struct Vigia {
    ultima: Option<Firma>,
}

impl Vigia {
    pub fn new(inicial: Option<Firma>) -> Vigia {
        Vigia { ultima: inicial }
    }

    pub fn cambio(&mut self, actual: Option<Firma>) -> bool {
        let distinta = actual != self.ultima;
        self.ultima = actual;
        distinta
    }
}

/// Si cambió alguno de los archivos. Se miran todos aunque uno ya haya cambiado, así cada uno
/// recuerda su última versión y no vuelve a avisar en la próxima mirada.
fn alguno_cambio(vigias: &mut [(PathBuf, Vigia)]) -> bool {
    vigias.iter_mut().fold(false, |cambio, (archivo, vigia)| vigia.cambio(firma(archivo)) || cambio)
}

/// Mira `archivos` mientras la app esté abierta y, cuando cambia alguno, avisa a la interfaz como lo
/// hace la app de Electron al terminar una vuelta.
pub fn vigilar(app: AppHandle, archivos: Vec<PathBuf>) {
    thread::spawn(move || {
        let mut vigias: Vec<_> = archivos.into_iter().map(|archivo| (archivo.clone(), Vigia::new(firma(&archivo)))).collect();
        loop {
            thread::sleep(CADA);
            if !alguno_cambio(&mut vigias) {
                continue;
            }
            let sesion = estado_de_la_sesion(&app.state::<Espejo>());
            for aviso in ["panel:changed", "materias:changed", "notifications:changed"] {
                let _ = app.emit(aviso, ());
            }
            let _ = app.emit("auth:changed", sesion);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archivo(nombre: &str) -> PathBuf {
        let carpeta = std::env::temp_dir().join(format!("colmena-vigia-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        fs::create_dir_all(&carpeta).unwrap();
        carpeta.join("datos.db")
    }

    #[test]
    fn sin_archivo_no_hay_firma() {
        assert_eq!(firma(&archivo("sin-archivo")), None);
    }

    #[test]
    fn reemplazar_el_archivo_como_electron_cambia_la_firma() {
        let archivo = archivo("reemplazo");
        fs::write(&archivo, b"version 1").unwrap();
        let antes = firma(&archivo);
        // Electron escribe aparte y renombra; con el mismo largo, cambia la hora.
        thread::sleep(Duration::from_millis(20));
        let tmp = archivo.with_extension("db.tmp");
        fs::write(&tmp, b"version 2").unwrap();
        fs::rename(&tmp, &archivo).unwrap();
        assert!(antes.is_some());
        assert_ne!(firma(&archivo), antes);
    }

    #[test]
    fn avisa_solo_cuando_la_version_es_otra() {
        let una = Firma { escrito: SystemTime::UNIX_EPOCH, largo: 10 };
        let otra = Firma { escrito: SystemTime::UNIX_EPOCH + Duration::from_secs(1), largo: 10 };
        let mut vigia = Vigia::new(Some(una));
        assert!(!vigia.cambio(Some(una)));
        assert!(vigia.cambio(Some(otra)));
        assert!(!vigia.cambio(Some(otra)));
    }

    #[test]
    fn avisa_cuando_el_archivo_desaparece_y_cuando_vuelve() {
        let una = Firma { escrito: SystemTime::UNIX_EPOCH, largo: 10 };
        let mut vigia = Vigia::new(Some(una));
        assert!(vigia.cambio(None));
        assert!(!vigia.cambio(None));
        assert!(vigia.cambio(Some(una)));
    }

    #[test]
    fn avisa_una_sola_vez_aunque_cambien_los_dos_archivos() {
        let datos = archivo("dos-archivos");
        let credenciales = datos.with_file_name("credenciales.bin");
        fs::write(&datos, b"base").unwrap();
        fs::write(&credenciales, b"cuenta").unwrap();
        let mut vigias: Vec<_> =
            [datos.clone(), credenciales.clone()].into_iter().map(|a| (a.clone(), Vigia::new(firma(&a)))).collect();
        assert!(!alguno_cambio(&mut vigias));

        fs::write(&datos, b"otra base").unwrap();
        fs::remove_file(&credenciales).unwrap();
        assert!(alguno_cambio(&mut vigias));
        assert!(!alguno_cambio(&mut vigias));
    }
}
