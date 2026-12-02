//! Con qué sitios habla la app con sus propios datos:
//! - los falsos de `npm run dev:rust`, el MIeL falso (`scripts/fake-miel.mjs`) y el Google falso
//!   (`scripts/fake-google.mjs`): solo en desarrollo y solo en esta misma PC;
//! - los reales, solo en una versión armada a propósito con `--features modo-real`, y nunca en desarrollo. Hasta el
//!   cambio final ninguna versión la usa, y Colmena (Rust) no le habla a los sitios reales.

use std::sync::{Arc, Mutex};

use tauri::Url;
use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

use crate::calendario::google::{ClienteDeGoogle, DireccionesDeGoogle};
use crate::credenciales::Sitio;

/// Las variables que pone `scripts/dev-rust.mjs`: la dirección del MIeL falso, y la del Google falso con su cliente.
const MIEL_FALSO: &str = "COLMENA_MIEL";
const GOOGLE_FALSO: [&str; 3] = ["COLMENA_GOOGLE", "COLMENA_GOOGLE_CLIENTE", "COLMENA_GOOGLE_SECRETO"];

/// Si esta versión habla con los sitios reales.
const MODO_REAL: bool = cfg!(all(feature = "modo-real", not(debug_assertions)));

/// El idioma con los sitios falsos: el de Chrome en Windows en español de Argentina.
const IDIOMA: &str = "es-419";

/// Donde se borra a mano un calendario que quedó en Google.
const PAGINA_DE_GOOGLE: &str = "https://calendar.google.com/calendar/r/settings";

pub struct Entorno {
    miel: Box<dyn Fn(Sitio) -> String + Send + Sync>,
    /// El MIeL que usa la cuenta ahora: "Ver en MIeL" abre sus páginas.
    actual: OrigenActual,
    /// Sin cliente de Google, el calendario no está disponible.
    pub google: Option<Google>,
    pub idioma: String,
    pub real: bool,
}

/// La dirección del MIeL de la cuenta.
#[derive(Clone, Default)]
pub struct OrigenActual(Arc<Mutex<String>>);

impl OrigenActual {
    pub fn leer(&self) -> String {
        self.0.lock().unwrap().clone()
    }
}

/// El Google con el que se conecta la cuenta.
pub struct Google {
    pub direcciones: DireccionesDeGoogle,
    pub cliente: ClienteDeGoogle,
    /// Lo que abre "Abrir Google Calendar" en Cuenta: donde se borra a mano un calendario que quedó.
    pub pagina: String,
    /// El falso autoriza solo, sin abrir el navegador.
    pub falso: bool,
}

impl Entorno {
    /// Los sitios falsos, si la app corre en desarrollo y la variable del MIeL apunta a esta misma PC.
    pub fn falso() -> Option<Entorno> {
        if !cfg!(debug_assertions) {
            return None;
        }
        let variable = |nombre: &str| std::env::var(nombre).ok();
        let miel = origen_local(&variable(MIEL_FALSO)?)?;
        let [origen, id, secreto] = GOOGLE_FALSO.map(variable);
        let google = origen.and_then(|o| origen_local(&o)).zip(id.zip(secreto)).map(|(origen, (id, secreto))| Google {
            direcciones: DireccionesDeGoogle::falso(&origen),
            cliente: ClienteDeGoogle { id, secreto },
            pagina: format!("{origen}/__pruebas/calendario"),
            falso: true,
        });
        // Los dos MIeL, el de la carrera y el de ingreso, son el mismo MIeL falso.
        Some(Entorno { miel: Box::new(move |_| miel.clone()), actual: OrigenActual::default(), google, idioma: IDIOMA.into(), real: false })
    }

    /// Los sitios reales, si esta versión se armó para ellos. El cliente de Google va adentro desde que se arma.
    pub fn real() -> Option<Entorno> {
        MODO_REAL.then(|| Entorno {
            miel: Box::new(|sitio| miel_real(sitio).into()),
            actual: OrigenActual::default(),
            google: google_real(option_env!("COLMENA_GOOGLE_ID"), option_env!("COLMENA_GOOGLE_SECRET")),
            idioma: idioma_de_chrome(&idioma_de_windows()),
            real: true,
        })
    }

    /// La dirección de un MIeL, que pasa a ser el de la cuenta.
    pub fn usar(&self, sitio: Sitio) -> String {
        let origen = (self.miel)(sitio);
        *self.actual.0.lock().unwrap() = origen.clone();
        origen
    }

    pub fn actual(&self) -> OrigenActual {
        self.actual.clone()
    }
}

/// Los dos MIeL, el de la carrera y el del curso de ingreso. Es el mismo sistema en otra dirección.
fn miel_real(sitio: Sitio) -> &'static str {
    match sitio {
        Sitio::Miel => "https://miel.unlam.edu.ar",
        Sitio::Ingreso => "https://mielingreso.unlam.edu.ar",
    }
}

/// Sin los dos datos del cliente, Google Calendar no está disponible, como en Electron.
fn google_real(id: Option<&str>, secreto: Option<&str>) -> Option<Google> {
    let dato = |dato: Option<&str>| dato.map(str::trim).filter(|d| !d.is_empty()).map(str::to_string);
    Some(Google {
        direcciones: DireccionesDeGoogle::de_google(),
        cliente: ClienteDeGoogle { id: dato(id)?, secreto: dato(secreto)? },
        pagina: PAGINA_DE_GOOGLE.into(),
        falso: false,
    })
}

/// El idioma de la interfaz de Windows ("es-AR"), o el de Argentina si no se puede saber.
fn idioma_de_windows() -> String {
    // LOCALE_NAME_MAX_LENGTH.
    let mut nombre = [0u16; 85];
    // SAFETY: `nombre` tiene el largo que se informa, y Windows escribe hasta ahí, con un cero al final.
    let largo = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), nombre.as_mut_ptr(), nombre.len() as i32, 0) };
    if largo < 2 { "es-AR".into() } else { String::from_utf16_lossy(&nombre[..largo as usize - 1]) }
}

/// Con qué idioma se muestra Chrome en un Windows en `locale`, como `app.getLocale()`: no tiene uno por cada país.
fn idioma_de_chrome(locale: &str) -> String {
    let (idioma, pais) = locale.split_once('-').unwrap_or((locale, ""));
    let pais = pais.rsplit('-').next().unwrap_or("").to_ascii_uppercase();
    match (idioma, pais.as_str()) {
        ("es", "" | "ES") => "es",
        ("es", _) => "es-419",
        ("en", "" | "US" | "PH" | "LR" | "PR") => "en-US",
        ("en", _) => "en-GB",
        ("pt", "BR") => "pt-BR",
        ("pt", _) => "pt-PT",
        ("zh", "TW" | "HK" | "MO") => "zh-TW",
        ("zh", _) => "zh-CN",
        _ => idioma,
    }
    .into()
}

/// Si se pidió copiar los datos de la Colmena de Electron de `npm run dev:fake` (`COLMENA_MUDAR=si`). Solo en desarrollo.
pub fn se_muda() -> bool {
    cfg!(debug_assertions) && std::env::var("COLMENA_MUDAR").is_ok_and(|valor| valor == "si")
}

/// El origen (`http://127.0.0.1:4010`) de una dirección en esta misma PC; `None` si es otra.
fn origen_local(direccion: &str) -> Option<String> {
    let url = Url::parse(direccion).ok()?;
    let local = matches!(url.host_str()?, "127.0.0.1" | "localhost" | "[::1]");
    (local && matches!(url.scheme(), "http" | "https")).then(|| url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_acepta_sitios_falsos_en_esta_misma_pc() {
        assert_eq!(origen_local("http://127.0.0.1:4010").as_deref(), Some("http://127.0.0.1:4010"));
        assert_eq!(origen_local("http://localhost:4010/principal/").as_deref(), Some("http://localhost:4010"));
        assert_eq!(origen_local("http://[::1]:4010").as_deref(), Some("http://[::1]:4010"));
        assert_eq!(origen_local("https://miel.unlam.edu.ar"), None);
        assert_eq!(origen_local("http://127.0.0.1.miel.unlam.edu.ar"), None);
        assert_eq!(origen_local("file://localhost/C:/x"), None);
        assert_eq!(origen_local("no es una dirección"), None);
    }

    #[test]
    fn en_desarrollo_nunca_se_habla_con_los_sitios_reales() {
        // Los tests corren como en desarrollo, también con `--features modo-real`.
        assert!(Entorno::real().is_none());
    }

    #[test]
    fn los_sitios_reales_son_los_de_electron() {
        let electron = include_str!("../../src/main/index.ts");
        for sitio in [Sitio::Miel, Sitio::Ingreso] {
            assert!(electron.contains(&format!("'{}'", miel_real(sitio))), "{sitio:?}");
        }
        assert_ne!(miel_real(Sitio::Miel), miel_real(Sitio::Ingreso));
    }

    #[test]
    fn sin_los_dos_datos_del_cliente_google_no_esta_disponible() {
        let google = google_real(Some("id"), Some(" secreto ")).unwrap();
        assert_eq!(google.cliente, ClienteDeGoogle { id: "id".into(), secreto: "secreto".into() });
        assert_eq!(google.direcciones, DireccionesDeGoogle::de_google());
        assert!(!google.falso);
        for (id, secreto) in [(None, Some("s")), (Some("i"), None), (Some(""), Some("s")), (Some("i"), Some(" "))] {
            assert!(google_real(id, secreto).is_none());
        }
    }

    #[test]
    fn el_idioma_es_el_que_usa_chrome_en_ese_windows() {
        for (windows, chrome) in [
            ("es-AR", "es-419"), ("es-MX", "es-419"), ("es-ES", "es"), ("es", "es"), ("en-US", "en-US"), ("en-GB", "en-GB"), ("en-AU", "en-GB"),
            ("pt-BR", "pt-BR"), ("pt-PT", "pt-PT"), ("zh-Hant-TW", "zh-TW"), ("zh-CN", "zh-CN"), ("fr-FR", "fr"), ("de", "de"),
        ] {
            assert_eq!(idioma_de_chrome(windows), chrome, "{windows}");
        }
        assert!(idioma_de_windows().len() >= 2);
    }

    #[test]
    fn el_miel_actual_es_el_ultimo_que_se_uso() {
        let entorno = Entorno {
            miel: Box::new(|sitio| format!("http://{sitio:?}.ejemplo").to_lowercase()),
            actual: OrigenActual::default(),
            google: None,
            idioma: IDIOMA.into(),
            real: false,
        };
        let actual = entorno.actual();
        assert_eq!(entorno.usar(Sitio::Miel), "http://miel.ejemplo");
        entorno.usar(Sitio::Ingreso);
        assert_eq!(actual.leer(), "http://ingreso.ejemplo");
    }
}
