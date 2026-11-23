// Sin la consola de Windows atrás de la ventana, salvo en desarrollo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Colmena (Rust): la misma interfaz de `src/renderer`, con la lógica en Rust. Convive con la app
//! de Electron: tiene su propia carpeta de datos, no le pide nada a MIeL y muestra los datos de la
//! de Electron (el modo espejo).

#[allow(dead_code)] // Lo usa la sesión, que todavía se usa solo en los tests.
mod archivo_protegido;
#[allow(dead_code)] // Todavía la usan solo los tests: se conecta a la app con el inicio de sesión.
mod base;
#[allow(dead_code)] // La usa la sesión, que todavía se usa solo en los tests.
mod chrome;
mod cifrado;
#[allow(dead_code)] // Todavía lo usan solo los tests: se conecta a la app con el inicio de sesión.
mod cliente;
#[allow(dead_code)] // Todavía las usan solo los tests: se conectan a la app con el inicio de sesión.
mod credenciales;
#[allow(dead_code)] // Todavía los usan solo los tests: se conectan a la app con la ventana.
mod cuenta;
mod espejo;
#[allow(dead_code)] // Todavía lo usan solo los tests: se conecta a la app con la sesión.
mod freno;
mod materias;
#[allow(dead_code)] // Todavía la usan solo los tests: se conecta a la app con las vueltas.
mod paginas;
mod panel;
#[cfg(test)]
mod paridad;
mod recordatorios;
#[allow(dead_code)] // Todavía lo usan solo los tests: se conecta a la app con la ventana.
mod servicio_de_sesion;
#[allow(dead_code)] // Todavía la usan solo los tests: la sesión se conecta a la app con el inicio de sesión.
mod sesion;
#[allow(dead_code)] // Todavía la usan solo los tests: se conecta a la app con el inicio de sesión.
mod sesion_frenada;
mod tema;
mod vigia;

use chrono::{DateTime, FixedOffset};
use rusqlite::Connection;
use serde_json::Value;
use tauri::webview::Color;
use tauri::{Manager, State, Theme, WebviewUrl, WebviewWindowBuilder};

use espejo::{ErrorDeEspejo, Espejo};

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

/// Lee de la base de la Colmena de Electron. Los errores le llegan a la interfaz como texto.
fn con_la_base<T>(espejo: &Espejo, leer: impl FnOnce(&Connection) -> Result<T, ErrorDeEspejo>) -> Result<T, String> {
    espejo.base().and_then(|base| leer(&base)).map_err(|err| err.mensaje().to_string())
}

fn ahora() -> DateTime<FixedOffset> {
    chrono::Local::now().fixed_offset()
}

/// El panel, con los datos de la Colmena de Electron.
#[tauri::command(async)]
fn panel_get(espejo: State<Espejo>) -> Result<panel::Panel, String> {
    con_la_base(&espejo, |base| {
        let cerrada_el = espejo::ajuste(base, "app_cerrada_el")?;
        panel::leer(base, ahora(), cerrada_el.as_deref()).map_err(|_| ErrorDeEspejo::Ilegible)
    })
}

#[tauri::command(async)]
fn materias_list(espejo: State<Espejo>) -> Result<Vec<materias::Resumen>, String> {
    con_la_base(&espejo, |base| materias::lista(base, ahora()).map_err(|_| ErrorDeEspejo::Ilegible))
}

/// `None` si la materia ya no está en MIeL.
#[tauri::command(async)]
fn materias_get(id: String, espejo: State<Espejo>) -> Result<Option<materias::Detalle>, String> {
    if !materias::es_id_de_miel(&id) {
        return Err("Materia inválida".to_string());
    }
    con_la_base(&espejo, |base| materias::detalle(base, ahora(), &id).map_err(|_| ErrorDeEspejo::Ilegible))
}

#[tauri::command(async)]
fn reminder_list(espejo: State<Espejo>) -> Result<Vec<recordatorios::Recordatorio>, String> {
    con_la_base(&espejo, |base| recordatorios::recordatorios(base).map_err(|_| ErrorDeEspejo::Ilegible))
}

#[tauri::command(async)]
fn notifications_list(espejo: State<Espejo>) -> Result<Vec<recordatorios::Notificacion>, String> {
    con_la_base(&espejo, |base| recordatorios::notificaciones(base).map_err(|_| ErrorDeEspejo::Ilegible))
}

#[tauri::command(async)]
fn notifications_unread(espejo: State<Espejo>) -> Result<i64, String> {
    con_la_base(&espejo, |base| recordatorios::sin_leer(base).map_err(|_| ErrorDeEspejo::Ilegible))
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let datos = app.path().data_dir()?;
            let electron = datos.join(CARPETA_DE_ELECTRON);
            app.manage(Espejo::new(electron.clone()));
            vigia::vigilar(app.handle().clone(), vec![electron.join("datos.db"), electron.join("credenciales.bin")]);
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
        .invoke_handler(tauri::generate_handler![
            auth_get_state,
            panel_get,
            materias_list,
            materias_get,
            reminder_list,
            notifications_list,
            notifications_unread,
            tema::theme_set
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo abrir Colmena (Rust)");
}
