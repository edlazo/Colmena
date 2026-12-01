//! La mudanza: la primera vez, Colmena (Rust) copia los datos de la Colmena de Electron y sigue con ellos. Solo lee la
//! carpeta de Electron: nunca escribe ni borra nada ahí.
//!
//! Lo que Electron protege con `safeStorage` se vuelve a proteger con DPAPI, y las cookies se guardan como las guarda
//! `SesionMiel`. La base se copia tal cual: es la misma, con la misma clave. Se copia todo aparte y `datos.db` va al
//! final: mientras no está, la mudanza no está hecha, y una cortada a la mitad empieza de nuevo.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::DateTime;
use serde_json::Value;
use tauri::Url;

use crate::archivo_protegido::ArchivoProtegido;
use crate::cifrado::{abrir_base, clave_de_la_base, ClaveDeElectron};
use crate::credenciales::{ArchivoDeCredenciales, Sitio};
use crate::materias::es_id_de_miel;

const BASE: &str = "datos.db";
const CLAVE: &str = "clave-datos.bin";
const CREDENCIALES: &str = "credenciales.bin";
const SESION: &str = "sesion.bin";

/// Donde se arma la copia, dentro de la carpeta de Colmena (Rust).
const APARTE: &str = "mudanza.tmp";

/// Error de Windows al pedir en exclusiva un archivo que otro programa tiene abierto.
const EN_USO: i32 = 32;

#[derive(Debug, PartialEq, Eq)]
pub enum Mudanza {
    Hecha,
    /// Ya hay datos de Colmena (Rust): no se pisan.
    NoHaceFalta,
    /// No hay una Colmena de Electron de la que copiar.
    SinDatos,
}

#[derive(Debug)]
pub enum ErrorDeMudanza {
    /// Copiar mientras escribe dejaría datos de dos momentos distintos, y las dos no pueden usar la cuenta a la vez.
    ElectronAbierta,
    /// La base está, pero no se puede abrir: es de otro usuario de Windows o está dañada.
    Ilegible,
    Archivo(io::Error),
}

impl fmt::Display for ErrorDeMudanza {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ErrorDeMudanza::ElectronAbierta => f.write_str("La Colmena de antes está abierta. Salí de ella desde el ícono junto al reloj y tocá Reintentar."),
            ErrorDeMudanza::Ilegible => f.write_str("Los datos de la Colmena de antes no se pueden leer. ¿Querés empezar sin ellos? No se borran: quedan donde están."),
            ErrorDeMudanza::Archivo(err) => write!(f, "No se pudieron copiar los datos de la Colmena de antes: {err}"),
        }
    }
}

impl std::error::Error for ErrorDeMudanza {}

impl From<io::Error> for ErrorDeMudanza {
    fn from(err: io::Error) -> Self {
        ErrorDeMudanza::Archivo(err)
    }
}

/// Copia a `destino` los datos de la Colmena de Electron. `origen_de` es la dirección de cada MIeL: las cookies
/// guardadas son del que usa la cuenta.
pub fn mudar(electron: &Path, destino: &Path, origen_de: impl Fn(Sitio) -> String) -> Result<Mudanza, ErrorDeMudanza> {
    // También con la mudanza hecha: las dos juntas, con la misma cuenta, duplicarían los pedidos y los inicios de sesión.
    let hecha = destino.join(BASE).try_exists()?;
    match esta_abierta(electron) {
        Ok(true) => return Err(ErrorDeMudanza::ElectronAbierta),
        Ok(false) => {}
        // Con la mudanza hecha ya no hay qué copiar: que no se pueda mirar (un antivirus, permisos) no frena cada inicio.
        Err(err) if !hecha => return Err(err.into()),
        Err(err) => eprintln!("No se pudo mirar si la Colmena de antes está abierta: {err}"),
    }
    if hecha {
        return Ok(Mudanza::NoHaceFalta);
    }
    if !electron.join(BASE).try_exists()? {
        return Ok(Mudanza::SinDatos);
    }
    // Sin alguno de estos dos archivos, la base no se puede abrir: reintentar no sirve.
    let leer = |nombre: &str| fs::read(electron.join(nombre)).map_err(|err| if err.kind() == ErrorKind::NotFound { ErrorDeMudanza::Ilegible } else { err.into() });
    let local_state = String::from_utf8(leer("Local State")?).map_err(|_| ErrorDeMudanza::Ilegible)?;
    let clave = ClaveDeElectron::desde_local_state(&local_state).ok_or(ErrorDeMudanza::Ilegible)?;
    // Se revisa que la base abra antes de copiar nada: sin ella, lo demás no sirve.
    let sellada = fs::read(electron.join(BASE))?;
    let clave_base = clave.desencriptar(&leer(CLAVE)?).ok_or(ErrorDeMudanza::Ilegible)?;
    let abierta = clave_de_la_base(&clave_base).and_then(|clave| abrir_base(&clave, &sellada));
    abierta.ok_or(ErrorDeMudanza::Ilegible)?;

    let aparte = destino.join(APARTE);
    borrar(&aparte)?;
    fs::create_dir_all(&aparte)?;
    ArchivoProtegido::new(aparte.join(CLAVE)).escribir(&clave_base)?;
    for nombre in [CREDENCIALES, "freno.bin", "google.bin"] {
        if let Some(texto) = leer_protegido(&clave, electron, nombre)? {
            ArchivoProtegido::new(aparte.join(nombre)).escribir(&texto)?;
        }
    }
    if let Some(texto) = leer_protegido(&clave, electron, SESION)? {
        let credenciales = ArchivoDeCredenciales(ArchivoProtegido::new(aparte.join(CREDENCIALES))).cargar();
        let origen = origen_de(credenciales.map_or(Sitio::Miel, |c| c.sitio));
        let cookies = cookies_de_electron(&texto, &origen);
        ArchivoProtegido::new(aparte.join(SESION)).escribir(&serde_json::to_vec(&cookies).map_err(io::Error::from)?)?;
    }
    for carpeta in ["material", "material-texto"] {
        copiar_material(&electron.join(carpeta), &aparte.join(carpeta))?;
    }
    copiar_si_esta(electron, &aparte, "simulacion.txt")?;
    // El modo claro u oscuro que ya se eligió en Colmena (Rust) queda.
    if !destino.join("tema.txt").try_exists()? {
        copiar_si_esta(electron, &aparte, "tema.txt")?;
    }

    // Si se abrió mientras se copiaba, la base que se leyó puede no ser la última. Se mira antes de mover nada: sin la
    // base, lo demás no tiene que quedar.
    if esta_abierta(electron)? {
        borrar(&aparte)?;
        return Err(ErrorDeMudanza::ElectronAbierta);
    }
    for entrada in fs::read_dir(&aparte)? {
        let entrada = entrada?;
        let llega = destino.join(entrada.file_name());
        // Restos de una mudanza cortada, o de una base que ya no está.
        borrar(&llega)?;
        fs::rename(entrada.path(), llega)?;
    }
    let base_aparte = aparte.join(BASE);
    fs::write(&base_aparte, sellada)?;
    fs::rename(base_aparte, destino.join(BASE))?;
    borrar(&aparte)?;
    Ok(Mudanza::Hecha)
}

/// Qué elige la persona cuando la mudanza no sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eleccion {
    Reintentar,
    /// Empezar sin los datos de Electron, que quedan donde están. Solo si no se pueden leer.
    Seguir,
    Cerrar,
}

/// Intenta la mudanza hasta que sale o la persona elige otra cosa (`None`: cerrar). Sin terminarla no se abre la app
/// sola, porque crearía una base vacía y la mudanza ya no se haría: empezar sin los datos lo decide la persona.
pub fn insistir(mut mudar: impl FnMut() -> Result<Mudanza, ErrorDeMudanza>, mut preguntar: impl FnMut(&ErrorDeMudanza) -> Eleccion) -> Option<Mudanza> {
    loop {
        match mudar() {
            Ok(mudanza) => return Some(mudanza),
            Err(err) => match preguntar(&err) {
                Eleccion::Reintentar => {}
                Eleccion::Seguir => return Some(Mudanza::SinDatos),
                Eleccion::Cerrar => return None,
            },
        }
    }
}

/// Cuántas veces y cada cuánto se espera a que termine de cerrarse la Colmena de Electron antes de preguntar.
const PACIENCIA: u32 = 20;
pub const ENTRE_MIRADAS: Duration = Duration::from_millis(500);

/// Hace la mudanza esperando un rato a que la Colmena de Electron termine de cerrarse: en el cambio es ella la que abre
/// esta, y recién después se cierra.
pub fn con_paciencia(mut mudar: impl FnMut() -> Result<Mudanza, ErrorDeMudanza>, mut esperar: impl FnMut()) -> Result<Mudanza, ErrorDeMudanza> {
    for _ in 0..PACIENCIA {
        match mudar() {
            Err(ErrorDeMudanza::ElectronAbierta) => esperar(),
            otro => return otro,
        }
    }
    mudar()
}

/// Tiene paciencia solo en el primer intento: en los que pide la persona, la espera parecería que no responde.
pub fn con_paciencia_al_empezar(mut mudar: impl FnMut() -> Result<Mudanza, ErrorDeMudanza>, mut esperar: impl FnMut()) -> impl FnMut() -> Result<Mudanza, ErrorDeMudanza> {
    let mut primero = true;
    move || if std::mem::take(&mut primero) { con_paciencia(&mut mudar, &mut esperar) } else { mudar() }
}

/// Cada cuánto se mira si se abrió la Colmena de Electron.
const CADA: Duration = Duration::from_secs(10);

/// Avisa mientras la Colmena de Electron esté abierta al lado de esta.
pub fn vigilar(electron: PathBuf, mientras_esta_abierta: impl Fn() + Send + 'static) {
    std::thread::spawn(move || loop {
        std::thread::sleep(CADA);
        revisar(&electron, &mientras_esta_abierta);
    });
}

fn revisar(electron: &Path, mientras_esta_abierta: impl Fn()) {
    if esta_abierta(electron).unwrap_or(false) {
        mientras_esta_abierta();
    }
}

/// Si la Colmena de Electron está abierta: mientras corre, Chromium tiene abierto `lockfile`. Uno que quedó de un corte
/// de luz no lo tiene abierto nadie.
fn esta_abierta(electron: &Path) -> io::Result<bool> {
    match OpenOptions::new().read(true).share_mode(0).open(electron.join("lockfile")) {
        Ok(_) => Ok(false),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) if err.raw_os_error() == Some(EN_USO) => Ok(true),
        Err(err) => Err(err),
    }
}

/// El texto de un archivo de `safeStorage`. Uno que no se puede desencriptar cuenta como que no está, como en Electron.
fn leer_protegido(clave: &ClaveDeElectron, carpeta: &Path, nombre: &str) -> io::Result<Option<Vec<u8>>> {
    match fs::read(carpeta.join(nombre)) {
        Ok(datos) => {
            let texto = clave.desencriptar(&datos);
            if texto.is_none() {
                eprintln!("No se pudo leer {nombre} de la Colmena de antes: se sigue sin él");
            }
            Ok(texto)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Las cookies que guardó Electron (`Cookie[]`, del MIeL en `origen`), como las guarda `SesionMiel`: el sitio y el texto
/// con que las mandaría. Las que no se entienden se saltean: a lo sumo hay que iniciar sesión de nuevo.
fn cookies_de_electron(texto: &[u8], origen: &str) -> Vec<(String, String)> {
    let Ok(Value::Array(cookies)) = serde_json::from_slice(texto) else { return Vec::new() };
    let Some(host) = Url::parse(origen).ok().and_then(|url| url.host_str().map(str::to_string)) else { return Vec::new() };
    cookies.iter().filter_map(|cookie| cookie_de_electron(cookie, &host)).collect()
}

fn cookie_de_electron(cookie: &Value, host: &str) -> Option<(String, String)> {
    // Un ";" o un salto de línea adentro cambiaría el resto de la cookie.
    let limpio = |campo: &str| Some(cookie.get(campo)?.as_str()?).filter(|t| !t.chars().any(|c| c == ';' || c.is_control()));
    let si = |campo: &str| cookie.get(campo).and_then(Value::as_bool).unwrap_or(false);
    let mut texto = format!("{}={}; Path={}", limpio("name")?, limpio("value")?, limpio("path").unwrap_or("/"));
    if !si("hostOnly") {
        texto += &format!("; Domain={}", limpio("domain")?.trim_start_matches('.'));
    }
    if let Some(vence) = cookie.get("expirationDate").and_then(Value::as_f64) {
        texto += &DateTime::from_timestamp(vence as i64, 0)?.format("; Expires=%a, %d %b %Y %H:%M:%S GMT").to_string();
    }
    if si("secure") {
        texto += "; Secure";
    }
    if si("httpOnly") {
        texto += "; HttpOnly";
    }
    match cookie.get("sameSite").and_then(Value::as_str) {
        Some("lax") => texto += "; SameSite=Lax",
        Some("strict") => texto += "; SameSite=Strict",
        Some("no_restriction") => texto += "; SameSite=None",
        _ => {}
    }
    let esquema = if si("secure") { "https" } else { "http" };
    Some((format!("{esquema}://{host}/"), texto))
}

/// Copia `<comisión>/<archivo>`, y nada más. `fs::copy` también copia la marca de internet de cada archivo.
fn copiar_material(desde: &Path, hasta: &Path) -> io::Result<()> {
    let comisiones = match fs::read_dir(desde) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        comisiones => comisiones?,
    };
    for comision in comisiones {
        let comision = comision?;
        if !comision.file_type()?.is_dir() || !comision.file_name().to_str().is_some_and(es_id_de_miel) {
            continue;
        }
        let carpeta = hasta.join(comision.file_name());
        fs::create_dir_all(&carpeta)?;
        for archivo in fs::read_dir(comision.path())? {
            let archivo = archivo?;
            if archivo.file_type()?.is_file() {
                fs::copy(archivo.path(), carpeta.join(archivo.file_name()))?;
            }
        }
    }
    Ok(())
}

fn copiar_si_esta(desde: &Path, hasta: &Path, nombre: &str) -> io::Result<()> {
    match fs::copy(desde.join(nombre), hasta.join(nombre)) {
        Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Borra un archivo o una carpeta de Colmena (Rust), si está.
fn borrar(ruta: &Path) -> io::Result<()> {
    let borrado = if ruta.is_dir() { fs::remove_dir_all(ruta) } else { fs::remove_file(ruta) };
    match borrado {
        Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
