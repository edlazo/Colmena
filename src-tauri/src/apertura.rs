//! Cómo sabe la puerta (la última Colmena de Electron, `src/main/relevo.ts`) que esta terminó de abrir: recién ahí saca
//! los accesos de la de antes. Que el proceso empiece no alcanza, porque la mudanza puede estar preguntando algo.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Está mientras la última que arrancó terminó de abrir.
const ABIERTA: &str = "abierta.txt";

/// Con qué código se sale cuando la persona deja la mudanza para otro momento: con 0, la puerta creería que ya había
/// otra abierta.
pub const SIN_ABRIR: i32 = 3;

/// Al empezar a abrir. Saca el aviso de la vez anterior, que ya no dice nada; si no se puede, se abre igual.
pub fn empezar(carpeta: &Path) -> PathBuf {
    let aviso = carpeta.join(ABIERTA);
    if let Err(err) = fs::remove_file(&aviso) {
        if err.kind() != ErrorKind::NotFound {
            eprintln!("No se pudo sacar el aviso de apertura anterior: {err}");
        }
    }
    aviso
}

/// Con la ventana armada. Si no se puede avisar, la puerta no saca nada: se abre igual.
pub fn terminar(aviso: &Path) {
    let carpeta = aviso.parent().map_or(Ok(()), fs::create_dir_all);
    if let Err(err) = carpeta.and_then(|()| fs::write(aviso, "")) {
        eprintln!("No se pudo avisar que Colmena abrió: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_aviso_esta_solo_despues_de_terminar_de_abrir() {
        let carpeta = std::env::temp_dir().join(format!("colmena-apertura-{}", std::process::id())).join("no está todavía");
        let aviso = empezar(&carpeta);
        assert!(!aviso.exists());

        terminar(&aviso);
        assert!(aviso.exists());

        // Al abrir de nuevo, el de la vez anterior no vale.
        assert_eq!(empezar(&carpeta), aviso);
        assert!(!aviso.exists());
        fs::remove_dir_all(carpeta.parent().unwrap()).unwrap();
    }
}
