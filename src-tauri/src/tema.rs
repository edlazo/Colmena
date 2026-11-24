//! El modo claro u oscuro que se elige en la barra de arriba. Va en un archivo de texto aparte
//! (`tema.txt`, como en la app de Electron): no es un dato de la cuenta y queda aunque se cierre
//! sesión. Se aplica antes de abrir la ventana, así no hay un destello del otro modo.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::webview::Color;
use tauri::{AppHandle, Manager, State, Theme, WebviewWindow};

/// El fondo de la ventana mientras carga la interfaz o se agranda: el de cada modo, sin destellos.
const FONDO_CLARO: Color = Color(0xF4, 0xFA, 0xF4, 0xFF);
const FONDO_OSCURO: Color = Color(0x0B, 0x18, 0x13, 0xFF);

/// `System` sigue el modo elegido en Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    System,
    Light,
    Dark,
}

impl Modo {
    fn leer(texto: &str) -> Option<Modo> {
        match texto.trim() {
            "system" => Some(Modo::System),
            "light" => Some(Modo::Light),
            "dark" => Some(Modo::Dark),
            _ => None,
        }
    }

    fn texto(self) -> &'static str {
        match self {
            Modo::System => "system",
            Modo::Light => "light",
            Modo::Dark => "dark",
        }
    }

    /// El tema que se le pide a la ventana; `None` deja el de Windows.
    pub fn tema(self) -> Option<Theme> {
        match self {
            Modo::System => None,
            Modo::Light => Some(Theme::Light),
            Modo::Dark => Some(Theme::Dark),
        }
    }
}

/// Dónde se guarda el modo elegido.
pub struct ArchivoDelTema(pub PathBuf);

/// El modo guardado; si todavía no se eligió o el archivo no se entiende, el de Windows.
pub fn guardado(archivo: &Path) -> Modo {
    fs::read_to_string(archivo)
        .ok()
        .and_then(|texto| Modo::leer(&texto))
        .unwrap_or(Modo::System)
}

fn guardar(archivo: &Path, modo: Modo) -> std::io::Result<()> {
    if let Some(carpeta) = archivo.parent() {
        fs::create_dir_all(carpeta)?;
    }
    fs::write(archivo, modo.texto())
}

/// `theme.set` de la interfaz. Un valor que no sea uno de los tres modos no llega: lo rechaza serde.
#[tauri::command]
pub fn theme_set(theme: Modo, app: AppHandle, archivo: State<ArchivoDelTema>) -> Result<Modo, String> {
    app.set_theme(theme.tema());
    if let Some(ventana) = app.get_webview_window("principal") {
        // Un fondo que no se pudo pintar solo se nota al agrandar la ventana: el modo se guarda igual.
        let _ = pintar_el_fondo(&ventana);
    }
    guardar(&archivo.0, theme).map_err(|_| "No se pudo guardar el modo".to_string())?;
    Ok(theme)
}

/// Pinta el fondo de la ventana con el del modo que tiene ahora. Con "system", el de Windows.
pub fn pintar_el_fondo(ventana: &WebviewWindow) -> tauri::Result<()> {
    let oscuro = ventana.theme()? == Theme::Dark;
    ventana.set_background_color(Some(if oscuro { FONDO_OSCURO } else { FONDO_CLARO }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archivo_de_prueba(nombre: &str) -> PathBuf {
        let carpeta = std::env::temp_dir().join(format!("colmena-tema-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        carpeta.join("tema.txt")
    }

    #[test]
    fn sin_archivo_sigue_a_windows() {
        assert_eq!(guardado(&archivo_de_prueba("sin-archivo")), Modo::System);
    }

    #[test]
    fn guarda_y_lee_cada_modo() {
        let archivo = archivo_de_prueba("cada-modo");
        for modo in [Modo::Light, Modo::Dark, Modo::System] {
            guardar(&archivo, modo).unwrap();
            assert_eq!(guardado(&archivo), modo);
        }
    }

    #[test]
    fn lee_el_archivo_de_electron_con_salto_de_linea() {
        assert_eq!(Modo::leer("dark\n"), Some(Modo::Dark));
    }

    #[test]
    fn un_archivo_que_no_se_entiende_sigue_a_windows() {
        let archivo = archivo_de_prueba("raro");
        fs::create_dir_all(archivo.parent().unwrap()).unwrap();
        fs::write(&archivo, "violeta").unwrap();
        assert_eq!(guardado(&archivo), Modo::System);
    }

    #[test]
    fn la_interfaz_solo_puede_mandar_los_tres_modos() {
        assert_eq!(serde_json::from_str::<Modo>("\"light\"").unwrap(), Modo::Light);
        assert!(serde_json::from_str::<Modo>("\"Light\"").is_err());
        assert!(serde_json::from_str::<Modo>("\"\"").is_err());
        assert!(serde_json::from_str::<Modo>("1").is_err());
    }
}
