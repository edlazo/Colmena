//! Baja los archivos del material de las materias que se siguen, como `MaterialDownloader`
//! (`src/core/material/downloader.ts`). La primera bajada de cada materia intenta una vez cada archivo; después se
//! bajan los nuevos, los que cambiaron de fecha o de tamaño y los que fallaron, hasta `MAX_INTENTOS` veces.
//!
//! El texto de los PDF, para la búsqueda, no lo saca Rust sino la ventana: al bajar una versión nueva de un PDF se
//! borra el texto de la anterior, y la ventana saca el de la nueva.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex};

use rusqlite::params;
use tokio_util::sync::CancellationToken;

use super::{formato, nombre_del_archivo, nombre_del_texto, Archivos, Formato};
use crate::base::{Base, ErrorDeBase};
use crate::ciclo::RelojLocal;
use crate::cliente::ErrorDeLectura;
use crate::freno::Clase;
use crate::paginas::{ErrorDePagina, TipoDeElemento};
use crate::panel::iso;
use crate::sesion_frenada::ErrorDePedido;

/// Un archivo que falla se deja de pedir solo después de esto; "Bajar ahora" lo intenta igual.
pub const MAX_INTENTOS: i64 = 3;

/// La versión que muestra MIeL ("subida|bytes"): si cambia, se vuelve a bajar.
pub(crate) const VERSION: &str = "m.subida || '|' || COALESCE(m.bytes, '')";

/// Lo que se le pide a MIeL para bajar. Lo cumple la sesión de la app. La primera bajada corre como tarea aparte,
/// así que todo tiene que poder pasar de un hilo a otro.
pub trait PaginasDelMaterial: Send + Sync + 'static {
    fn bajar(&self, ruta: &str, clase: Clase, cancelar: &CancellationToken) -> impl Future<Output = Result<Vec<u8>, ErrorDeLectura>> + Send;
    /// Intenta recuperar la sesión de MIeL. Devuelve si quedó iniciada.
    fn retomar_la_sesion(&self) -> impl Future<Output = bool> + Send;
}

/// Un archivo para bajar, con la versión que muestra MIeL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoPendiente {
    pub comision_id: String,
    pub id: String,
    pub url: String,
    pub archivo: Option<String>,
    pub version: String,
    /// Parte de la primera bajada de su materia: el freno la cuenta aparte.
    pub primera: bool,
}

/// Por qué se deja de bajar: no es culpa del archivo, así que no cuenta como intento fallido.
#[derive(Debug)]
pub enum CorteDeLaBajada {
    /// Un corte, el freno, la falta de conexión o una sesión que no se pudo recuperar.
    Miel(ErrorDeLectura),
    Base(ErrorDeBase),
}

impl fmt::Display for CorteDeLaBajada {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CorteDeLaBajada::Miel(err) => write!(f, "{}", err.mensaje()),
            CorteDeLaBajada::Base(err) => write!(f, "{err}"),
        }
    }
}

impl From<ErrorDeBase> for CorteDeLaBajada {
    fn from(err: ErrorDeBase) -> Self {
        CorteDeLaBajada::Base(err)
    }
}

/// No se pudo ordenar la carpeta del material.
#[derive(Debug)]
pub enum ErrorDeLaCarpeta {
    Base(ErrorDeBase),
    Disco(io::Error),
}

impl fmt::Display for ErrorDeLaCarpeta {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ErrorDeLaCarpeta::Base(err) => write!(f, "{err}"),
            ErrorDeLaCarpeta::Disco(err) => write!(f, "{err}"),
        }
    }
}

impl From<rusqlite::Error> for ErrorDeLaCarpeta {
    fn from(err: rusqlite::Error) -> Self {
        ErrorDeLaCarpeta::Base(err.into())
    }
}

impl From<io::Error> for ErrorDeLaCarpeta {
    fn from(err: io::Error) -> Self {
        ErrorDeLaCarpeta::Disco(err)
    }
}

type Resultado<T> = Result<T, ErrorDeBase>;

pub struct Bajador<P> {
    base: Arc<Mutex<Base>>,
    paginas: P,
    archivos: Archivos,
    /// El texto de los PDF, en su propia carpeta: no va al lado del material.
    textos: Archivos,
    reloj: RelojLocal,
}

impl<P: PaginasDelMaterial> Bajador<P> {
    pub fn new(base: Arc<Mutex<Base>>, paginas: P, archivos: Archivos, textos: Archivos, reloj: RelojLocal) -> Bajador<P> {
        Bajador { base, paginas, archivos, textos, reloj }
    }

    /// Lo que falta bajar, en el orden de las materias y de MIeL. Con `primera`, solo lo de las materias cuya
    /// primera bajada no terminó y que todavía no se intentó; sin `primera`, lo de las demás.
    pub fn pendientes(&self, primera: bool, limite: i64) -> Resultado<Vec<ArchivoPendiente>> {
        if limite <= 0 {
            return Ok(vec![]);
        }
        let cuales = if primera { "c.material_bajado_el IS NULL AND m.intentos = 0" } else { "c.material_bajado_el IS NOT NULL AND m.intentos < ?1" };
        let consulta = format!(
            "SELECT m.comision_id, m.id, m.url, m.archivo, {VERSION}
             FROM material m JOIN comisiones c ON c.id = m.comision_id
             WHERE c.seguida = 1 AND c.material_leido_el IS NOT NULL AND m.tipo = 'archivo'
               AND (m.bajado_de IS NULL OR m.bajado_de <> {VERSION}) AND {cuales}
             ORDER BY c.orden, m.orden
             LIMIT ?2"
        );
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(&consulta)?;
        let fila = |f: &rusqlite::Row| {
            Ok(ArchivoPendiente { comision_id: f.get(0)?, id: f.get(1)?, url: f.get(2)?, archivo: f.get(3)?, version: f.get(4)?, primera })
        };
        // En la primera bajada `?1` no se usa, pero va igual: los parámetros están numerados.
        let pendientes = consulta.query_map(params![MAX_INTENTOS, limite], fila)?.collect::<rusqlite::Result<_>>()?;
        Ok(pendientes)
    }

    /// El archivo para bajar ahora, pedido por el usuario. `None` si no es un archivo o ya está al día.
    pub fn uno(&self, comision_id: &str, id: &str) -> Resultado<Option<ArchivoPendiente>> {
        let consulta = format!(
            "SELECT m.url, m.archivo, {VERSION} FROM material m
             WHERE m.comision_id = ? AND m.id = ? AND m.tipo = 'archivo' AND (m.bajado_de IS NULL OR m.bajado_de <> {VERSION})"
        );
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(&consulta)?;
        let mut filas = consulta.query([comision_id, id])?;
        let Some(fila) = filas.next()? else { return Ok(None) };
        // Lo que pide el usuario cuenta para el día, no para la primera bajada.
        Ok(Some(ArchivoPendiente {
            comision_id: comision_id.into(),
            id: id.into(),
            url: fila.get(0)?,
            archivo: fila.get(1)?,
            version: fila.get(2)?,
            primera: false,
        }))
    }

    /// Baja un archivo y anota cómo salió. Devuelve si quedó bajado. Un corte, el freno, la falta de conexión o
    /// una sesión que no se pudo recuperar no son culpa del archivo: no cuentan como intento fallido y se
    /// devuelven como error, para que quien baja deje de pedir.
    pub async fn bajar(&self, archivo: &ArchivoPendiente, cancelar: &CancellationToken, manual: bool) -> Result<bool, CorteDeLaBajada> {
        let clase = if archivo.primera {
            Clase::PrimeraBajada
        } else if manual {
            Clase::Manual
        } else {
            Clase::Vuelta
        };
        let leido = match self.paginas.bajar(&archivo.url, clase, cancelar).await {
            Err(err) if !cancelar.is_cancelled() && err.puede_ser_la_sesion_vencida() && self.paginas.retomar_la_sesion().await => {
                self.paginas.bajar(&archivo.url, clase, cancelar).await
            }
            otro => otro,
        };
        let motivo = match leido {
            Err(err) if cancelar.is_cancelled() || corta_la_bajada(&err) => return Err(CorteDeLaBajada::Miel(err)),
            Err(err) => err.mensaje(),
            Ok(_) if cancelar.is_cancelled() => return Err(CorteDeLaBajada::Miel(ErrorDePedido::Cancelado.into())),
            Ok(bytes) => match self.guardar(archivo, &bytes) {
                Ok(()) => {
                    self.base.lock().unwrap().escribir(|tx| {
                        tx.execute(
                            "UPDATE material SET bajado_de = ?, intentos = 0, fallo = NULL WHERE comision_id = ? AND id = ?",
                            params![archivo.version, archivo.comision_id, archivo.id],
                        )
                    })?;
                    return Ok(true);
                }
                Err(err) => err.to_string(),
            },
        };
        self.base.lock().unwrap().escribir(|tx| {
            tx.execute(
                "UPDATE material SET intentos = intentos + 1, fallo = ? WHERE comision_id = ? AND id = ?",
                params![motivo, archivo.comision_id, archivo.id],
            )
        })?;
        Ok(false)
    }

    /// Guarda el archivo. Si es un PDF, borra el texto de la versión anterior: la ventana saca el de esta.
    fn guardar(&self, archivo: &ArchivoPendiente, bytes: &[u8]) -> io::Result<()> {
        let nombre = nombre_del_archivo(&archivo.id, archivo.archivo.as_deref());
        self.archivos.escribir(&archivo.comision_id, &nombre, bytes)?;
        if formato(&TipoDeElemento::Archivo, archivo.archivo.as_deref()) == Formato::Pdf {
            // Si el texto no se puede borrar, la bajada vale igual, como en Electron.
            if let Err(err) = self.textos.borrar(&archivo.comision_id, Some(&nombre_del_texto(&nombre))) {
                eprintln!("No se pudo borrar el texto anterior de un PDF: {err}");
            }
        }
        Ok(())
    }

    /// Da por terminada la primera bajada de las materias que ya intentaron todos sus archivos. Devuelve sus
    /// números, para avisar "Material cargado".
    pub fn terminar_la_primera(&self) -> Resultado<Vec<String>> {
        let ahora = iso((self.reloj)().fixed_offset());
        self.base.lock().unwrap().escribir(|tx| {
            let consulta = format!(
                "SELECT c.id FROM comisiones c
                 WHERE c.seguida = 1 AND c.material_leido_el IS NOT NULL AND c.material_bajado_el IS NULL
                   AND NOT EXISTS (SELECT 1 FROM material m WHERE m.comision_id = c.id AND m.tipo = 'archivo'
                                     AND (m.bajado_de IS NULL OR m.bajado_de <> {VERSION}) AND m.intentos = 0)
                 ORDER BY c.orden"
            );
            let listas: Vec<String> = tx.prepare(&consulta)?.query_map([], |f| f.get(0))?.collect::<rusqlite::Result<_>>()?;
            for id in &listas {
                tx.execute("UPDATE comisiones SET material_bajado_el = ? WHERE id = ?", [&ahora, id])?;
            }
            Ok(listas)
        })
    }

    /// Borra de la PC lo que ya no está en la base: lo que el docente sacó o renombró y las materias que ya no
    /// figuran en MIeL. Las que se dejaron de seguir conservan su material. Los textos siguen a sus archivos. No
    /// tiene que correr mientras se baja algo.
    pub fn limpiar(&self) -> Result<(), ErrorDeLaCarpeta> {
        let (esperados, comisiones) = {
            let base = self.base.lock().unwrap();
            let mut esperados: HashMap<String, HashSet<String>> = HashMap::new();
            let mut consulta = base.conexion().prepare("SELECT comision_id, id, archivo FROM material WHERE tipo = 'archivo'")?;
            let mut filas = consulta.query([])?;
            while let Some(fila) = filas.next()? {
                let (comision_id, id, archivo): (String, String, Option<String>) = (fila.get(0)?, fila.get(1)?, fila.get(2)?);
                esperados.entry(comision_id).or_default().insert(nombre_del_archivo(&id, archivo.as_deref()));
            }
            let comisiones: HashSet<String> =
                base.conexion().prepare("SELECT id FROM comisiones")?.query_map([], |f| f.get(0))?.collect::<rusqlite::Result<_>>()?;
            (esperados, comisiones)
        };
        let podar = |archivos: &Archivos, nombre: fn(&str) -> String| -> io::Result<()> {
            for (comision_id, nombres) in archivos.lista()? {
                if !comisiones.contains(&comision_id) {
                    archivos.borrar(&comision_id, None)?;
                    continue;
                }
                let queridos: HashSet<String> = esperados.get(&comision_id).into_iter().flatten().map(|n| nombre(n)).collect();
                for guardado in nombres.iter().filter(|n| !queridos.contains(*n)) {
                    archivos.borrar(&comision_id, Some(guardado))?;
                }
            }
            Ok(())
        };
        podar(&self.archivos, str::to_string)?;
        podar(&self.textos, nombre_del_texto)?;
        Ok(())
    }

    /// Al cerrar sesión: borra todo el material y sus textos de la PC.
    pub fn borrar_todo(&self) -> io::Result<()> {
        for archivos in [&self.archivos, &self.textos] {
            for comision_id in archivos.lista()?.keys() {
                archivos.borrar(comision_id, None)?;
            }
        }
        Ok(())
    }
}

/// El freno, un corte, la falta de conexión o una sesión que no volvió: no es culpa del archivo. Una respuesta
/// inesperada de MIeL (un 404, por ejemplo) sí cuenta como intento fallido.
fn corta_la_bajada(err: &ErrorDeLectura) -> bool {
    match err {
        ErrorDeLectura::Pedido(ErrorDePedido::Inesperada(_)) | ErrorDeLectura::Pagina(ErrorDePagina::Inesperada(_)) => false,
        ErrorDeLectura::Pedido(_) | ErrorDeLectura::Pagina(ErrorDePagina::SinSesion) => true,
    }
}

#[cfg(test)]
mod tests;
