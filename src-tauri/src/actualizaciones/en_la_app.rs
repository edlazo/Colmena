//! El actualizador de Tauri, que busca en el canal de Colmena (Rust) de `edlazo/colmena-releases` (el `latest.json`
//! de `tauri.conf.json`) y solo instala versiones firmadas con la clave de Colmena (Rust).

use std::sync::Mutex;

use tauri::AppHandle;
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

use super::Actualizador;

pub struct ActualizadorDeTauri {
    updater: Updater,
    /// La versión que encontró la última búsqueda, y lo que se bajó de ella.
    encontrada: Mutex<Option<Update>>,
    bajada: Mutex<Option<Vec<u8>>>,
}

/// El servidor de versiones falso (`npm run dev:actualizaciones`): su `latest.json` y la clave pública con la que
/// firma. Solo en desarrollo.
fn servidor_falso() -> Option<(tauri::Url, String)> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let url = std::env::var("COLMENA_ACTUALIZACIONES").ok()?;
    let url = tauri::Url::parse(&url).ok().filter(|u| u.host_str() == Some("127.0.0.1"))?;
    Some((url, std::env::var("COLMENA_ACTUALIZACIONES_CLAVE").ok()?))
}

impl ActualizadorDeTauri {
    /// `None` en desarrollo, salvo con el servidor de versiones falso: solo la app instalada se actualiza.
    pub fn de_la_app(app: &AppHandle) -> Option<ActualizadorDeTauri> {
        let builder = match servidor_falso() {
            Some((url, clave)) => app.updater_builder().endpoints(vec![url]).ok()?.pubkey(clave),
            None if cfg!(debug_assertions) => return None,
            None => app.updater_builder(),
        };
        match builder.build() {
            Ok(updater) => Some(ActualizadorDeTauri { updater, encontrada: Mutex::default(), bajada: Mutex::default() }),
            Err(err) => {
                eprintln!("No se pudo armar el actualizador: {err}");
                None
            }
        }
    }
}

/// Cuánto lleva bajado, de 0 a 100. Sin el tamaño total, 0.
fn porcentaje(bajado: u64, total: Option<u64>) -> u8 {
    match total {
        Some(total) if total > 0 => (bajado.min(total) * 100 / total) as u8,
        _ => 0,
    }
}

impl Actualizador for ActualizadorDeTauri {
    async fn buscar(&self) -> Result<Option<String>, String> {
        let update = self.updater.check().await.map_err(|err| err.to_string())?;
        let version = update.as_ref().map(|u| u.version.clone());
        *self.encontrada.lock().unwrap() = update;
        *self.bajada.lock().unwrap() = None;
        Ok(version)
    }

    async fn bajar(&self, progreso: impl Fn(u8) + Send) -> Result<(), String> {
        let update = self.encontrada.lock().unwrap().clone().ok_or("No hay una versión nueva para bajar")?;
        let mut bajado = 0u64;
        // `download` revisa la firma antes de devolver lo bajado.
        let bytes = update
            .download(
                move |pedazo, total| {
                    bajado += pedazo as u64;
                    progreso(porcentaje(bajado, total));
                },
                || {},
            )
            .await
            .map_err(|err| err.to_string())?;
        *self.bajada.lock().unwrap() = Some(bytes);
        Ok(())
    }

    fn instalar(&self, reabrir: bool) -> Result<(), String> {
        let update = self.encontrada.lock().unwrap().clone().ok_or("No hay una versión nueva para instalar")?;
        let bajada = self.bajada.lock().unwrap();
        let bytes = bajada.as_ref().ok_or("La versión nueva no está bajada")?;
        // En Windows, si sale bien, corre el instalador y cierra la app: no vuelve.
        update.restart_after_install(reabrir).install(bytes).map_err(|err| err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_porcentaje_va_de_0_a_100_y_sin_el_total_queda_en_0() {
        assert_eq!(porcentaje(0, Some(200)), 0);
        assert_eq!(porcentaje(83, Some(200)), 41);
        assert_eq!(porcentaje(200, Some(200)), 100);
        assert_eq!(porcentaje(250, Some(200)), 100);
        assert_eq!(porcentaje(50, None), 0);
        assert_eq!(porcentaje(50, Some(0)), 0);
    }
}
