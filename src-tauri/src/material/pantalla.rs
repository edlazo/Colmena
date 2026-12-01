//! La pestaña y la sección Material, como `MaterialService` (`src/core/material/material-service.ts`): el material
//! de una materia en el orden de MIeL, la búsqueda (también en el texto de los PDF bajados) y el progreso de la
//! bajada. Lo que llega de la ventana se revisa como `readBusqueda` (`src/main/material-ipc.ts`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, Mutex};

use chrono::NaiveDate;
use rusqlite::{params_from_iter, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use super::bajador::VERSION;
use super::{formato, nombre_del_archivo, nombre_del_texto, tipo_guardado, Archivos, Formato};
use crate::base::{Base, ErrorDeBase};
use crate::paginas::TipoDeElemento;

type Resultado<T> = Result<T, ErrorDeBase>;

/// El archivo que se está bajando en este momento, si hay uno: la comisión y el número.
pub type Bajando = Box<dyn Fn() -> Option<(String, String)> + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EstadoDeArchivo {
    PorBajar,
    Bajando,
    Bajado,
    NoSePudo,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Elemento {
    pub id: String,
    pub formato: Formato,
    pub nombre: String,
    pub descripcion: Option<String>,
    pub lectura: String,
    pub subida: String,
    pub bytes: Option<i64>,
    /// `None` en links y videos.
    pub estado: Option<EstadoDeArchivo>,
    /// Por qué no se pudo bajar.
    pub motivo: Option<String>,
    /// Hasta que se abre en Colmena.
    pub sin_ver: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Seccion {
    pub nombre: String,
    pub descripcion: Option<String>,
    pub elementos: Vec<Elemento>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Carpeta {
    pub nombre: String,
    pub descripcion: Option<String>,
    pub secciones: Vec<Seccion>,
}

/// El material de una materia, en el orden de MIeL.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialDeMateria {
    pub comision_id: String,
    /// Última vez que se leyó la lista; `None` = todavía no se leyó.
    pub leido_el: Option<String>,
    pub carpetas: Vec<Carpeta>,
}

/// Filtros de la sección Material. Un campo que no está no filtra.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Busqueda {
    pub texto: String,
    pub formatos: Option<Vec<Formato>>,
    pub obligatoria: Option<bool>,
    pub desde: Option<String>,
    pub hasta: Option<String>,
    pub sin_ver: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoDeBusqueda {
    #[serde(flatten)]
    pub elemento: Elemento,
    pub comision_id: String,
    pub materia: String,
    pub carpeta: String,
    pub seccion: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgresoDeMateria {
    pub comision_id: String,
    pub materia: String,
    pub bajados: i64,
    pub total: i64,
    pub bytes_en_la_pc: i64,
}

/// Un archivo que falta bajar, para "Ver cuáles".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivoPorBajar {
    pub comision_id: String,
    pub materia: String,
    pub id: String,
    pub nombre: String,
    pub estado: EstadoDeArchivo,
}

/// Progreso de la bajada y espacio que ocupa, de las materias que se siguen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progreso {
    pub bajados: i64,
    pub total: i64,
    pub por_materia: Vec<ProgresoDeMateria>,
    pub faltan: Vec<ArchivoPorBajar>,
}

/// Un renglón de la tabla `material`, con su materia.
struct Fila {
    comision_id: String,
    materia: String,
    id: String,
    carpeta: String,
    carpeta_descripcion: Option<String>,
    seccion: String,
    seccion_descripcion: Option<String>,
    tipo: TipoDeElemento,
    nombre: String,
    descripcion: Option<String>,
    lectura: String,
    subida: String,
    bytes: Option<i64>,
    archivo: Option<String>,
    /// La versión que está en la PC y la que muestra MIeL ("subida|bytes").
    bajado_de: Option<String>,
    version: String,
    intentos: i64,
    fallo: Option<String>,
    abierto_el: Option<String>,
}

impl Fila {
    fn es_un_pdf_bajado(&self) -> bool {
        self.bajado_de.as_deref() == Some(self.version.as_str()) && formato(&self.tipo, self.archivo.as_deref()) == Formato::Pdf
    }

    /// El texto de este PDF, por versión.
    fn clave_del_texto(&self) -> String {
        format!("{}/{}/{}", self.comision_id, self.id, self.version)
    }
}

pub struct PantallaDelMaterial {
    base: Arc<Mutex<Base>>,
    bajando: Bajando,
    textos: Archivos,
    /// El texto de los PDF bajados, ya listo para buscar, por versión. Se lee del disco la primera vez.
    leidos: Mutex<HashMap<String, String>>,
}

impl PantallaDelMaterial {
    pub fn new(base: Arc<Mutex<Base>>, bajando: Bajando, textos: Archivos) -> PantallaDelMaterial {
        PantallaDelMaterial { base, bajando, textos, leidos: Mutex::default() }
    }

    /// `None` si la comisión ya no está en MIeL.
    pub fn materia(&self, comision_id: &str) -> Resultado<Option<MaterialDeMateria>> {
        let leido_el: Option<Option<String>> = {
            let base = self.base.lock().unwrap();
            base.conexion().query_row("SELECT material_leido_el FROM comisiones WHERE id = ?", [comision_id], |f| f.get(0)).optional()?
        };
        let Some(leido_el) = leido_el else { return Ok(None) };

        // Los renglones vienen en el orden de la página: una carpeta o sección nueva empieza donde cambia el nombre.
        let mut carpetas: Vec<Carpeta> = vec![];
        let bajando = (self.bajando)();
        for fila in self.filas("m.comision_id = ?", &[comision_id])? {
            if carpetas.last().is_none_or(|c| c.nombre != fila.carpeta) {
                carpetas.push(Carpeta { nombre: fila.carpeta.clone(), descripcion: fila.carpeta_descripcion.clone(), secciones: vec![] });
            }
            let carpeta = carpetas.last_mut().unwrap();
            if carpeta.secciones.last().is_none_or(|s| s.nombre != fila.seccion) {
                carpeta.secciones.push(Seccion { nombre: fila.seccion.clone(), descripcion: fila.seccion_descripcion.clone(), elementos: vec![] });
            }
            carpeta.secciones.last_mut().unwrap().elementos.push(elemento(&fila, bajando.as_ref()));
        }
        Ok(Some(MaterialDeMateria { comision_id: comision_id.into(), leido_el, carpetas }))
    }

    /// Busca en el material de las materias que se siguen, en el orden de las materias y de MIeL. En los PDF
    /// bajados busca también en su texto.
    pub fn buscar(&self, busqueda: &Busqueda) -> Resultado<Vec<ResultadoDeBusqueda>> {
        let palabras: Vec<String> = plano(&busqueda.texto).split_whitespace().map(str::to_string).collect();
        let filas = self.filas("c.seguida = 1", &[])?;
        let textos = if palabras.is_empty() { HashMap::new() } else { self.textos_de(&filas) };
        let bajando = (self.bajando)();
        let mut resultados = vec![];
        for fila in filas {
            let e = elemento(&fila, bajando.as_ref());
            let en_la_fila = [fila.nombre.as_str(), fila.descripcion.as_deref().unwrap_or(""), &fila.carpeta, &fila.seccion].join(" ");
            let donde = format!("{} {}", plano(&en_la_fila), textos.get(&fila.clave_del_texto()).map_or("", String::as_str));
            let pasa = palabras.iter().all(|palabra| donde.contains(palabra.as_str()))
                && busqueda.formatos.as_ref().is_none_or(|formatos| formatos.contains(&e.formato))
                && busqueda.obligatoria.is_none_or(|obligatoria| (plano(&fila.lectura) == "obligatoria") == obligatoria)
                && busqueda.desde.as_ref().is_none_or(|desde| fila.subida >= *desde)
                && busqueda.hasta.as_ref().is_none_or(|hasta| fila.subida <= *hasta)
                && busqueda.sin_ver.is_none_or(|sin_ver| e.sin_ver == sin_ver);
            if pasa {
                resultados.push(ResultadoDeBusqueda { elemento: e, comision_id: fila.comision_id, materia: fila.materia, carpeta: fila.carpeta, seccion: fila.seccion });
            }
        }
        Ok(resultados)
    }

    /// Cuánto falta bajar de las materias que se siguen y cuánto ocupa.
    pub fn progreso(&self) -> Resultado<Progreso> {
        let mut progreso = Progreso::default();
        let bajando = (self.bajando)();
        for fila in self.filas("c.seguida = 1 AND m.tipo = 'archivo'", &[])? {
            let e = elemento(&fila, bajando.as_ref());
            if progreso.por_materia.last().is_none_or(|m| m.comision_id != fila.comision_id) {
                let materia = ProgresoDeMateria { comision_id: fila.comision_id.clone(), materia: fila.materia.clone(), bajados: 0, total: 0, bytes_en_la_pc: 0 };
                progreso.por_materia.push(materia);
            }
            let materia = progreso.por_materia.last_mut().unwrap();
            materia.total += 1;
            progreso.total += 1;
            match e.estado {
                Some(EstadoDeArchivo::Bajado) => {
                    materia.bajados += 1;
                    progreso.bajados += 1;
                    materia.bytes_en_la_pc += e.bytes.unwrap_or(0);
                }
                Some(estado) => progreso.faltan.push(ArchivoPorBajar {
                    comision_id: fila.comision_id,
                    materia: fila.materia,
                    id: fila.id,
                    nombre: fila.nombre,
                    estado,
                }),
                None => {}
            }
        }
        Ok(progreso)
    }

    /// El texto de los PDF bajados, ya listo para buscar. Lo que ya no se busca (otra versión, se borró o se dejó de
    /// seguir) se suelta. Un PDF sin texto todavía (la ventana lo está sacando) se lee la próxima vez.
    fn textos_de(&self, filas: &[Fila]) -> HashMap<String, String> {
        let pdfs: Vec<&Fila> = filas.iter().filter(|f| f.es_un_pdf_bajado()).collect();
        let actuales: HashSet<String> = pdfs.iter().map(|f| f.clave_del_texto()).collect();
        let mut leidos = self.leidos.lock().unwrap();
        leidos.retain(|clave, _| actuales.contains(clave));
        for fila in pdfs {
            if leidos.contains_key(&fila.clave_del_texto()) {
                continue;
            }
            let nombre = nombre_del_texto(&nombre_del_archivo(&fila.id, fila.archivo.as_deref()));
            if let Ok(texto) = self.textos.ruta(&fila.comision_id, &nombre).and_then(fs::read_to_string) {
                leidos.insert(fila.clave_del_texto(), plano(&texto));
            }
        }
        leidos.clone()
    }

    fn filas(&self, donde: &str, parametros: &[&str]) -> Resultado<Vec<Fila>> {
        let consulta = format!(
            "SELECT m.comision_id, c.nombre, m.id, m.carpeta, m.carpeta_descripcion, m.seccion, m.seccion_descripcion,
               m.tipo, m.nombre, m.descripcion, m.lectura, m.subida, m.bytes, m.archivo, m.bajado_de,
               {VERSION}, m.intentos, m.fallo, m.abierto_el
             FROM material m JOIN comisiones c ON c.id = m.comision_id
             WHERE {donde}
             ORDER BY c.orden, m.orden"
        );
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(&consulta)?;
        let filas = consulta
            .query_map(params_from_iter(parametros), |f| {
                Ok(Fila {
                    comision_id: f.get(0)?,
                    materia: f.get(1)?,
                    id: f.get(2)?,
                    carpeta: f.get(3)?,
                    carpeta_descripcion: f.get(4)?,
                    seccion: f.get(5)?,
                    seccion_descripcion: f.get(6)?,
                    tipo: tipo_guardado(&f.get::<_, String>(7)?),
                    nombre: f.get(8)?,
                    descripcion: f.get(9)?,
                    lectura: f.get(10)?,
                    subida: f.get(11)?,
                    bytes: f.get(12)?,
                    archivo: f.get(13)?,
                    bajado_de: f.get(14)?,
                    version: f.get(15)?,
                    intentos: f.get(16)?,
                    fallo: f.get(17)?,
                    abierto_el: f.get(18)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(filas)
    }
}

fn elemento(fila: &Fila, bajando: Option<&(String, String)>) -> Elemento {
    let estado = (fila.tipo == TipoDeElemento::Archivo).then(|| {
        if bajando.is_some_and(|(c, id)| *c == fila.comision_id && *id == fila.id) {
            EstadoDeArchivo::Bajando
        } else if fila.bajado_de.as_deref() == Some(fila.version.as_str()) {
            EstadoDeArchivo::Bajado
        } else if fila.intentos > 0 {
            EstadoDeArchivo::NoSePudo
        } else {
            EstadoDeArchivo::PorBajar
        }
    });
    Elemento {
        id: fila.id.clone(),
        formato: formato(&fila.tipo, fila.archivo.as_deref()),
        nombre: fila.nombre.clone(),
        descripcion: fila.descripcion.clone(),
        lectura: fila.lectura.clone(),
        subida: fila.subida.clone(),
        bytes: fila.bytes,
        estado,
        motivo: if estado == Some(EstadoDeArchivo::NoSePudo) { fila.fallo.clone() } else { None },
        sin_ver: fila.abierto_el.is_none(),
    }
}

/// Sin acentos ni mayúsculas, para buscar.
fn plano(texto: &str) -> String {
    texto.nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().to_lowercase()
}

/// Revisa los filtros que llegan de la ventana. Los campos de más se ignoran.
pub fn busqueda_valida(valor: &Value) -> Result<Busqueda, String> {
    let invalida = || "Búsqueda inválida".to_string();
    let filtro = || "Filtro inválido".to_string();
    let campos = valor.as_object().ok_or_else(invalida)?;
    let texto = campos.get("texto").and_then(Value::as_str).filter(|t| t.encode_utf16().count() <= 200).ok_or_else(invalida)?;
    let mut busqueda = Busqueda { texto: texto.into(), ..Busqueda::default() };
    if let Some(formatos) = campos.get("formatos") {
        let formatos = formatos.as_array().filter(|f| f.len() <= TODOS_LOS_FORMATOS.len()).ok_or("Formatos inválidos")?;
        let leidos = formatos.iter().map(|f| f.as_str().and_then(formato_por_nombre)).collect::<Option<Vec<_>>>().ok_or("Formatos inválidos")?;
        busqueda.formatos = Some(leidos);
    }
    if let Some(obligatoria) = campos.get("obligatoria") {
        busqueda.obligatoria = Some(obligatoria.as_bool().ok_or_else(filtro)?);
    }
    if let Some(sin_ver) = campos.get("sinVer") {
        busqueda.sin_ver = Some(sin_ver.as_bool().ok_or_else(filtro)?);
    }
    if let Some(desde) = campos.get("desde") {
        busqueda.desde = Some(dia_que_existe(desde)?);
    }
    if let Some(hasta) = campos.get("hasta") {
        busqueda.hasta = Some(dia_que_existe(hasta)?);
    }
    Ok(busqueda)
}

const TODOS_LOS_FORMATOS: [Formato; 9] = [
    Formato::Pdf,
    Formato::Imagen,
    Formato::Documento,
    Formato::Presentacion,
    Formato::Planilla,
    Formato::Comprimido,
    Formato::Otro,
    Formato::Link,
    Formato::Video,
];

fn formato_por_nombre(nombre: &str) -> Option<Formato> {
    TODOS_LOS_FORMATOS.into_iter().find(|f| serde_json::to_value(f).ok().and_then(|v| v.as_str().map(|n| n == nombre)).unwrap_or(false))
}

/// `aaaa-mm-dd` de un día que existe: el 31/02 no pasa.
fn dia_que_existe(valor: &Value) -> Result<String, String> {
    let forma = |t: &&str| t.len() == 10 && t.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    let texto = valor.as_str().filter(forma).ok_or("Fecha inválida")?;
    NaiveDate::parse_from_str(texto, "%Y-%m-%d").map(|_| texto.to_string()).map_err(|_| "Fecha inválida".to_string())
}

#[cfg(test)]
mod tests;
