//! Abre el material, como `MaterialOpener` (`src/core/material/opener.ts`): en el visor de Colmena, con su programa
//! de Windows o en el navegador. Nunca abre nada fuera de la carpeta `material`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rusqlite::OptionalExtension;
use serde::Serialize;
use tauri::http::{Request, Response};

use super::bajador::VERSION;
use super::textos::es_la_ventana;
use super::{formato, nombre_del_archivo, tipo_guardado, Archivos, Formato};
use crate::base::{Base, ErrorDeBase};
use crate::ciclo::RelojLocal;
use crate::materias::es_id_de_miel;
use crate::paginas::TipoDeElemento;
use crate::panel::iso;

/// El protocolo con el que el visor pide un PDF o una imagen ya bajados. En Windows, Tauri lo atiende en esta
/// dirección: `http://colmena-material.localhost/archivo/<comisión>/<número>`.
pub const PROTOCOLO_DEL_VISOR: &str = "colmena-material";

/// Dónde lee la ventana un archivo bajado.
pub fn direccion_del_visor(comision_id: &str, id: &str) -> String {
    format!("http://{PROTOCOLO_DEL_VISOR}.localhost/archivo/{comision_id}/{id}")
}

/// Cómo se abrió un elemento. `Visor`: un PDF o una imagen, que la ventana muestra con esa dirección. `Afuera`: se
/// abrió con su programa de Windows o en el navegador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "en", rename_all = "lowercase")]
pub enum Apertura {
    Visor { url: String },
    Afuera,
    Error { motivo: String },
}

/// Lo que el sistema hace por la app, como `shell` de Electron.
pub trait Escritorio: Send + Sync {
    /// Abre un archivo o una carpeta con su programa de Windows.
    fn abrir(&self, ruta: &std::path::Path) -> Result<(), String>;
    fn abrir_en_el_navegador(&self, url: &str) -> Result<(), String>;
    fn mostrar_en_la_carpeta(&self, ruta: &std::path::Path);
}

/// Lo que se pide alrededor de abrir: bajar el archivo en el momento y avisarle a MIeL.
pub trait AlrededorDeLaApertura: Send + Sync {
    /// Baja un archivo en el momento, como pedido del usuario.
    fn bajar_ahora(&self, comision_id: &str, id: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// Le avisa a MIeL que se abrió un link o un video, como hace su página. No se espera: si MIeL no responde, el
    /// link ya está abierto igual.
    fn avisar_que_se_abrio(&self, comision_id: &str, id: &str);
    /// Un elemento dejó de estar sin ver.
    fn al_cambiar(&self);
}

/// Se ven en el visor de Colmena.
fn va_al_visor(formato: Formato) -> bool {
    matches!(formato, Formato::Pdf | Formato::Imagen)
}

/// Se abren con su programa de Windows. Lo demás solo se muestra en su carpeta: un programa (`.exe`, `.bat`, `.js`)
/// se ejecutaría con un clic, y no todos respetan la marca de venido de internet.
fn se_abre_con_windows(formato: Formato) -> bool {
    matches!(formato, Formato::Pdf | Formato::Imagen | Formato::Documento | Formato::Presentacion | Formato::Planilla | Formato::Comprimido)
}

struct Fila {
    tipo: TipoDeElemento,
    url: String,
    archivo: Option<String>,
    version: String,
    bajado_de: Option<String>,
    fallo: Option<String>,
}

impl Fila {
    fn bajado(&self) -> bool {
        self.tipo == TipoDeElemento::Archivo && self.bajado_de.as_deref() == Some(self.version.as_str())
    }

    fn formato(&self) -> Formato {
        formato(&self.tipo, self.archivo.as_deref())
    }
}

pub struct AbridorDelMaterial<E, A> {
    base: Arc<Mutex<Base>>,
    archivos: Archivos,
    escritorio: E,
    alrededor: A,
    reloj: RelojLocal,
}

impl<E: Escritorio, A: AlrededorDeLaApertura> AbridorDelMaterial<E, A> {
    pub fn new(base: Arc<Mutex<Base>>, archivos: Archivos, escritorio: E, alrededor: A, reloj: RelojLocal) -> AbridorDelMaterial<E, A> {
        AbridorDelMaterial { base, archivos, escritorio, alrededor, reloj }
    }

    /// Si es un archivo sin bajar, lo baja antes. Abrirlo lo saca de "sin ver".
    pub async fn abrir(&self, comision_id: &str, id: &str) -> Result<Apertura, ErrorDeBase> {
        let error = |motivo: &str| Ok(Apertura::Error { motivo: motivo.into() });
        let Some(mut fila) = self.fila(comision_id, id)? else { return error("Ese material ya no está en MIeL.") };

        if fila.tipo != TipoDeElemento::Archivo {
            if !es_una_pagina_web(&fila.url) {
                return error("La dirección no es una página web.");
            }
            if let Err(motivo) = self.escritorio.abrir_en_el_navegador(&fila.url) {
                return error(&motivo);
            }
            self.visto(comision_id, id)?;
            self.alrededor.avisar_que_se_abrio(comision_id, id);
            return Ok(Apertura::Afuera);
        }

        if !fila.bajado() {
            if let Err(motivo) = self.alrededor.bajar_ahora(comision_id, id).await {
                return error(&motivo);
            }
            match self.fila(comision_id, id)? {
                Some(bajada) if bajada.bajado() => fila = bajada,
                otra => return error(otra.and_then(|f| f.fallo).as_deref().unwrap_or("No se pudo bajar el archivo.")),
            }
        }

        self.visto(comision_id, id)?;
        let formato = fila.formato();
        if va_al_visor(formato) {
            return Ok(Apertura::Visor { url: direccion_del_visor(comision_id, id) });
        }
        let Ok(ruta) = self.archivos.ruta(comision_id, &nombre_del_archivo(id, fila.archivo.as_deref())) else {
            return error("No se pudo abrir el archivo.");
        };
        if !se_abre_con_windows(formato) {
            self.escritorio.mostrar_en_la_carpeta(&ruta);
            return Ok(Apertura::Afuera);
        }
        match self.escritorio.abrir(&ruta) {
            Ok(()) => Ok(Apertura::Afuera),
            Err(motivo) => error(&motivo),
        }
    }

    /// "Abrir con Windows", desde el visor.
    pub fn abrir_afuera(&self, comision_id: &str, id: &str) -> Result<(), String> {
        let (ruta, formato) = self.bajado(comision_id, id)?;
        if !se_abre_con_windows(formato) {
            self.escritorio.mostrar_en_la_carpeta(&ruta);
            return Ok(());
        }
        self.escritorio.abrir(&ruta)
    }

    /// "Mostrar en la carpeta".
    pub fn mostrar_en_la_carpeta(&self, comision_id: &str, id: &str) -> Result<(), String> {
        let (ruta, _) = self.bajado(comision_id, id)?;
        self.escritorio.mostrar_en_la_carpeta(&ruta);
        Ok(())
    }

    /// "Mostrar la carpeta" de una materia.
    pub fn mostrar_la_carpeta(&self, comision_id: &str) -> Result<(), String> {
        let sin_nada = || "Todavía no se bajó nada de esta materia.".to_string();
        let carpeta = self.archivos.carpeta(comision_id).map_err(|_| sin_nada())?;
        if !carpeta.is_dir() {
            return Err(sin_nada());
        }
        self.escritorio.abrir(&carpeta).map_err(|_| sin_nada())
    }

    /// Para el protocolo del visor: dónde está un PDF o una imagen ya bajados. `None` para cualquier otra cosa.
    pub fn ruta_del_visor(&self, comision_id: &str, id: &str) -> Option<PathBuf> {
        let fila = self.fila(comision_id, id).ok()??;
        if !fila.bajado() || !va_al_visor(fila.formato()) {
            return None;
        }
        self.archivos.ruta(comision_id, &nombre_del_archivo(id, fila.archivo.as_deref())).ok()
    }

    fn bajado(&self, comision_id: &str, id: &str) -> Result<(PathBuf, Formato), String> {
        let todavia_no = || "Ese archivo todavía no se bajó.".to_string();
        let fila = self.fila(comision_id, id).map_err(|err| err.to_string())?.filter(Fila::bajado).ok_or_else(todavia_no)?;
        let ruta = self.archivos.ruta(comision_id, &nombre_del_archivo(id, fila.archivo.as_deref())).map_err(|_| todavia_no())?;
        Ok((ruta, fila.formato()))
    }

    fn fila(&self, comision_id: &str, id: &str) -> Result<Option<Fila>, ErrorDeBase> {
        let base = self.base.lock().unwrap();
        let fila = base
            .conexion()
            .query_row(
                &format!("SELECT m.tipo, m.url, m.archivo, {VERSION}, m.bajado_de, m.fallo FROM material m WHERE m.comision_id = ? AND m.id = ?"),
                [comision_id, id],
                |f| {
                    let tipo = tipo_guardado(&f.get::<_, String>(0)?);
                    Ok(Fila { tipo, url: f.get(1)?, archivo: f.get(2)?, version: f.get(3)?, bajado_de: f.get(4)?, fallo: f.get(5)? })
                },
            )
            .optional()?;
        Ok(fila)
    }

    fn visto(&self, comision_id: &str, id: &str) -> Result<(), ErrorDeBase> {
        let ahora = iso((self.reloj)().fixed_offset());
        self.base.lock().unwrap().escribir(|tx| {
            tx.execute("UPDATE material SET abierto_el = COALESCE(abierto_el, ?) WHERE comision_id = ? AND id = ?", [&ahora, comision_id, id])
        })?;
        self.alrededor.al_cambiar();
        Ok(())
    }
}

/// El tipo con el que el visor recibe un PDF o una imagen.
fn tipo_para_el_visor(ruta: &std::path::Path) -> &'static str {
    let extension = ruta.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}

/// Atiende el protocolo del visor: los PDF y las imágenes ya bajados, pedidos por comisión y número, y nada más.
/// `ruta_de` dice dónde está cada uno.
pub fn servir_al_visor(pedido: &Request<Vec<u8>>, desarrollo: bool, ruta_de: impl FnOnce(&str, &str) -> Option<PathBuf>) -> Response<Vec<u8>> {
    let no_esta = || Response::builder().status(404).body(Vec::new()).unwrap();
    let partes: Vec<&str> = pedido.uri().path().split('/').collect();
    let ["", "archivo", comision_id, id] = partes[..] else { return no_esta() };
    if !es_id_de_miel(comision_id) || !es_id_de_miel(id) {
        return no_esta();
    }
    let Some(ruta) = ruta_de(comision_id, id) else { return no_esta() };
    let Ok(bytes) = std::fs::read(&ruta) else { return no_esta() };
    let mut respuesta = Response::builder()
        .header("Content-Type", tipo_para_el_visor(&ruta))
        .header("X-Content-Type-Options", "nosniff")
        .header("Vary", "Origin");
    // La ventana lee los PDF para sacarles el texto: es otro origen, así que necesita permiso. Nadie más lo recibe.
    let origen = pedido.headers().get("Origin").and_then(|o| o.to_str().ok()).unwrap_or("");
    if es_la_ventana(origen, desarrollo) {
        respuesta = respuesta.header("Access-Control-Allow-Origin", origen);
    }
    respuesta.body(bytes).unwrap_or_else(|_| no_esta())
}

/// Solo `http` y `https`: un `javascript:` o un `file:` no se abre.
fn es_una_pagina_web(direccion: &str) -> bool {
    tauri::Url::parse(direccion).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(test)]
mod tests;
