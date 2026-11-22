// Sin la consola de Windows atrás de la ventana, salvo en desarrollo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Colmena (Rust): la misma interfaz de `src/renderer`, con la lógica en Rust. Convive con la app
//! de Electron: tiene su propia carpeta de datos, no le pide nada a MIeL y muestra los datos de la
//! de Electron (el modo espejo).

mod cifrado;
mod espejo;
mod panel;
mod tema;

use serde_json::Value;
use tauri::webview::Color;
use tauri::{Manager, State, Theme, WebviewUrl, WebviewWindowBuilder};

use espejo::Espejo;

/// La carpeta de datos, junto a la de la app de Electron ("Colmena") y separada de ella.
const CARPETA_DE_DATOS: &str = "Colmena (Rust)";

/// La carpeta de la app de Electron que se muestra. En desarrollo, la de `npm run dev:fake`, para no
/// mezclarse con la cuenta real.
const CARPETA_DE_ELECTRON: &str = if cfg!(debug_assertions) { "Colmena (pruebas)" } else { "Colmena" };

/// El fondo de la ventana mientras carga la interfaz: el de cada modo, sin destellos.
const FONDO_CLARO: Color = Color(0xF4, 0xFA, 0xF4, 0xFF);
const FONDO_OSCURO: Color = Color(0x0B, 0x18, 0x13, 0xFF);

/// Mientras la sesión no esté en Rust, la de la Colmena de Electron. Los comandos del espejo leen y
/// desencriptan la base entera: con `async` corren fuera del hilo de la ventana y no la traban.
#[tauri::command(async)]
fn auth_get_state(espejo: State<Espejo>) -> Value {
    espejo::estado_de_la_sesion(&espejo)
}

/// El panel, con los datos de la Colmena de Electron.
#[tauri::command(async)]
fn panel_get(espejo: State<Espejo>) -> Result<panel::Panel, String> {
    let base = espejo.base().map_err(|err| err.mensaje().to_string())?;
    let leido = espejo::ajuste(&base, "app_cerrada_el")
        .and_then(|cerrada_el| {
            panel::leer(&base, chrono::Local::now().fixed_offset(), cerrada_el.as_deref())
                .map_err(|_| espejo::ErrorDeEspejo::Ilegible)
        });
    leido.map_err(|err| err.mensaje().to_string())
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let datos = app.path().data_dir()?;
            app.manage(Espejo::new(datos.join(CARPETA_DE_ELECTRON)));
            let carpeta = datos.join(CARPETA_DE_DATOS);
            let archivo_del_tema = carpeta.join("tema.txt");
            let modo = tema::guardado(&archivo_del_tema);
            app.manage(tema::ArchivoDelTema(archivo_del_tema));
            app.set_theme(modo.tema());

            let ventana = WebviewWindowBuilder::new(app, "principal", WebviewUrl::App("tauri.html".into()))
                .title("Colmena")
                .inner_size(1280.0, 800.0)
                .min_inner_size(1024.0, 640.0)
                .theme(modo.tema())
                .build()?;
            let oscuro = ventana.theme()? == Theme::Dark;
            ventana.set_background_color(Some(if oscuro { FONDO_OSCURO } else { FONDO_CLARO }))?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![auth_get_state, panel_get, tema::theme_set])
        .run(tauri::generate_context!())
        .expect("no se pudo abrir Colmena (Rust)");
}
