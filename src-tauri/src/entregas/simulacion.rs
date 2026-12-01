//! El modo simulación de las entregas, como `SimulationSetting` (`src/main/simulation.ts`): hace todos los pasos
//! menos el envío. Va en un archivo de texto aparte, como el tema: es de esta PC, no de la cuenta. Sin archivo está
//! prendido: la primera entrega real sale solo después de apagarlo a propósito.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Simulacion {
    archivo: PathBuf,
    prendida: AtomicBool,
}

impl Simulacion {
    pub fn new(archivo: PathBuf) -> Simulacion {
        // Si todavía no se tocó, o dice cualquier otra cosa, queda prendido.
        let guardada = fs::read_to_string(&archivo).unwrap_or_default();
        Simulacion { archivo, prendida: AtomicBool::new(guardada.trim() != "apagado") }
    }

    pub fn prendida(&self) -> bool {
        self.prendida.load(Ordering::SeqCst)
    }

    pub fn cambiar(&self, prendida: bool) -> io::Result<bool> {
        fs::write(&self.archivo, if prendida { "prendido" } else { "apagado" })?;
        self.prendida.store(prendida, Ordering::SeqCst);
        Ok(prendida)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archivo_nuevo(nombre: &str) -> PathBuf {
        let carpeta = std::env::temp_dir().join(format!("colmena-simulacion-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        fs::create_dir_all(&carpeta).unwrap();
        carpeta.join("simulacion.txt")
    }

    /// Los casos de `tests/simulation.test.ts`.
    #[test]
    fn sin_archivo_o_con_cualquier_otra_cosa_el_modo_simulacion_esta_prendido() {
        let archivo = archivo_nuevo("prendido");
        assert!(Simulacion::new(archivo.clone()).prendida());
        fs::write(&archivo, "no se").unwrap();
        assert!(Simulacion::new(archivo).prendida());
    }

    #[test]
    fn apagarlo_queda_guardado_para_la_proxima_vez_que_se_abra_la_app() {
        let archivo = archivo_nuevo("apagado");
        assert_eq!(Simulacion::new(archivo.clone()).cambiar(false).unwrap(), false);
        assert_eq!(fs::read_to_string(&archivo).unwrap(), "apagado");
        assert!(!Simulacion::new(archivo).prendida());
    }
}
