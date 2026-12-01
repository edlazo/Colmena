//! Con qué sitios habla la app con sus propios datos. Por ahora, solo con los falsos de `npm run dev:rust`: el MIeL falso
//! (`scripts/fake-miel.mjs`) y el Google falso (`scripts/fake-google.mjs`). Existen solo en desarrollo y solo en esta
//! misma PC: hasta el cambio final, Colmena (Rust) no le habla a los sitios reales.

use std::sync::{Arc, Mutex};

use tauri::Url;

use crate::calendario::google::{ClienteDeGoogle, DireccionesDeGoogle};
use crate::credenciales::Sitio;

/// Las variables que pone `scripts/dev-rust.mjs`: la dirección del MIeL falso, y la del Google falso con su cliente.
const MIEL_FALSO: &str = "COLMENA_MIEL";
const GOOGLE_FALSO: [&str; 3] = ["COLMENA_GOOGLE", "COLMENA_GOOGLE_CLIENTE", "COLMENA_GOOGLE_SECRETO"];

/// El idioma de la interfaz como lo informa Chrome en Windows en español de Argentina. En el cambio
/// final hay que leerlo de Windows, como `app.getLocale()`.
const IDIOMA: &str = "es-419";

pub struct Entorno {
    miel: Box<dyn Fn(Sitio) -> String + Send + Sync>,
    /// El MIeL que usa la cuenta ahora: "Ver en MIeL" abre sus páginas.
    actual: OrigenActual,
    /// Sin cliente de Google, el calendario no está disponible.
    pub google: Option<Google>,
    pub idioma: String,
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
        Some(Entorno { miel: Box::new(move |_| miel.clone()), actual: OrigenActual::default(), google, idioma: IDIOMA.into() })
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
    fn el_miel_actual_es_el_ultimo_que_se_uso() {
        let entorno = Entorno {
            miel: Box::new(|sitio| format!("http://{sitio:?}.ejemplo").to_lowercase()),
            actual: OrigenActual::default(),
            google: None,
            idioma: IDIOMA.into(),
        };
        let actual = entorno.actual();
        assert_eq!(entorno.usar(Sitio::Miel), "http://miel.ejemplo");
        entorno.usar(Sitio::Ingreso);
        assert_eq!(actual.leer(), "http://ingreso.ejemplo");
    }
}
