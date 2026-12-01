//! Lo que Colmena hace en Google Calendar, como `GoogleCalendarClient` (`src/core/calendar/google-calendar.ts`):
//! solo con su propio calendario, por el permiso `calendar.app.created`.

use std::sync::Arc;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::Serialize;
use serde_json::Value;

use super::google::{ErrorDeGoogle, PermisoDeGoogle};
use super::http::{Http, Metodo, PedidoHttp};

/// Lo que deja tal cual `encodeURIComponent`: un id de calendario lleva `@`, que va codificado.
const COMPONENTE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');

/// Una fecha y hora de un evento, como `aaaa-mm-ddThh:mm:ss` en `timeZone`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Momento {
    pub date_time: String,
    pub time_zone: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Alarma {
    /// Siempre `popup`.
    pub method: &'static str,
    pub minutes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alarmas {
    /// Siempre `false`: valen las alarmas del evento, no las del calendario.
    pub use_default: bool,
    pub overrides: Vec<Alarma>,
}

/// Un evento de Google Calendar, con lo que Colmena le carga. Los campos van en el orden de Electron: el JSON es la
/// firma que dice si el evento cambió.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventoDeCalendario {
    pub summary: String,
    pub description: String,
    pub start: Momento,
    pub end: Momento,
    pub reminders: Alarmas,
    /// Siempre `confirmed`: así, actualizar un evento que alguien borró en Google lo vuelve a mostrar.
    pub status: &'static str,
}

/// Lo que se le pide a Google Calendar. Lo cumple `CalendarioDeGoogle`; los tests lo cumplen en memoria.
pub trait ApiDeCalendar: Send + Sync {
    /// Crea un calendario y devuelve su id.
    fn crear_calendario(&self, nombre: &str, zona: &str) -> impl Future<Output = Result<String, ErrorDeGoogle>> + Send;
    /// Crea un evento con el id que se le da. Si ese id ya existe, Google responde 409.
    fn crear_evento(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
    /// Reemplaza un evento que creó Colmena.
    fn cambiar_evento(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
    fn borrar_evento(&self, calendario: &str, evento_id: &str) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
    /// Borra un calendario que creó Colmena, con todos sus eventos.
    fn borrar_calendario(&self, calendario: &str) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
}

/// La API de Google Calendar por HTTP, con un permiso vigente en cada pedido.
pub struct CalendarioDeGoogle<H> {
    http: Arc<H>,
    permiso: Arc<PermisoDeGoogle<H>>,
}

impl<H: Http> CalendarioDeGoogle<H> {
    pub fn new(http: Arc<H>, permiso: Arc<PermisoDeGoogle<H>>) -> Self {
        CalendarioDeGoogle { http, permiso }
    }

    async fn llamar(&self, metodo: Metodo, ruta: &str, cuerpo: Option<String>) -> Result<Value, ErrorDeGoogle> {
        let permiso = self.permiso.vigente().await?;
        let pedido = PedidoHttp {
            metodo,
            url: format!("{}{ruta}", self.permiso.google().calendar),
            cabeceras: vec![("Authorization", format!("Bearer {permiso}")), ("Content-Type", "application/json".into())],
            cuerpo,
        };
        let respuesta = self.http.pedir(pedido).await.map_err(|_| ErrorDeGoogle::SinConexion)?;
        if !(200..300).contains(&respuesta.estado) {
            let mensaje = format!("Google Calendar respondió {} a {} {ruta}", respuesta.estado, metodo.nombre());
            return Err(ErrorDeGoogle::Respuesta { estado: respuesta.estado, mensaje });
        }
        // Borrar responde 204, sin cuerpo.
        if respuesta.estado == 204 {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&respuesta.cuerpo).map_err(|_| ErrorDeGoogle::Otro("Google Calendar respondió algo que no se entiende.".into()))
    }
}

fn componente(texto: &str) -> String {
    utf8_percent_encode(texto, COMPONENTE).to_string()
}

fn json(valor: &impl Serialize) -> Option<String> {
    serde_json::to_string(valor).ok()
}

impl<H: Http> ApiDeCalendar for CalendarioDeGoogle<H> {
    async fn crear_calendario(&self, nombre: &str, zona: &str) -> Result<String, ErrorDeGoogle> {
        let creado = self.llamar(Metodo::Post, "/calendars", json(&serde_json::json!({ "summary": nombre, "timeZone": zona }))).await?;
        creado.get("id").and_then(Value::as_str).map(str::to_string).ok_or_else(|| ErrorDeGoogle::Otro("Google Calendar no devolvió el calendario.".into()))
    }

    async fn crear_evento(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario) -> Result<(), ErrorDeGoogle> {
        /// El evento con su id al final, como `{ ...evento, id }`.
        #[derive(Serialize)]
        struct ConId<'a> {
            #[serde(flatten)]
            evento: &'a EventoDeCalendario,
            id: &'a str,
        }
        let ruta = format!("/calendars/{}/events", componente(calendario));
        self.llamar(Metodo::Post, &ruta, json(&ConId { evento, id: evento_id })).await.map(|_| ())
    }

    async fn cambiar_evento(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario) -> Result<(), ErrorDeGoogle> {
        let ruta = format!("/calendars/{}/events/{}", componente(calendario), componente(evento_id));
        self.llamar(Metodo::Put, &ruta, json(evento)).await.map(|_| ())
    }

    async fn borrar_evento(&self, calendario: &str, evento_id: &str) -> Result<(), ErrorDeGoogle> {
        let ruta = format!("/calendars/{}/events/{}", componente(calendario), componente(evento_id));
        self.llamar(Metodo::Delete, &ruta, None).await.map(|_| ())
    }

    async fn borrar_calendario(&self, calendario: &str) -> Result<(), ErrorDeGoogle> {
        self.llamar(Metodo::Delete, &format!("/calendars/{}", componente(calendario)), None).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests;
