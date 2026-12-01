//! El permiso de Google, como `GoogleAuth` (`src/core/calendar/google-auth.ts`): la dirección para autorizar con
//! PKCE, el cambio del código por los permisos, un permiso vigente para cada pedido a Calendar y desconectar.
//! Lo que queda de la cuenta va encriptado aparte de la base (`google.bin`): si se borra la base, igual se sabe qué
//! calendario borrar.

use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Local, TimeDelta};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::http::{Http, Metodo, PedidoHttp};
use crate::archivo_protegido::ArchivoProtegido;
use crate::ciclo::RelojLocal;

/// El permiso de Calendar que pide Colmena: crear su propio calendario y manejar sus eventos.
pub const PERMISO_DE_CALENDAR: &str = "https://www.googleapis.com/auth/calendar.app.created";

/// Con `openid email`, además, el mail de la cuenta: para mostrar en Cuenta cuál se conectó.
pub const PERMISOS: &str = "https://www.googleapis.com/auth/calendar.app.created openid email";

/// Dónde está cada parte de Google. En el modo pruebas, todo en el Google falso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DireccionesDeGoogle {
    pub autorizar: String,
    pub permisos: String,
    pub revocar: String,
    pub calendar: String,
}

impl DireccionesDeGoogle {
    pub fn de_google() -> DireccionesDeGoogle {
        DireccionesDeGoogle {
            autorizar: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            permisos: "https://oauth2.googleapis.com/token".into(),
            revocar: "https://oauth2.googleapis.com/revoke".into(),
            calendar: "https://www.googleapis.com/calendar/v3".into(),
        }
    }

    /// El Google falso de `scripts/fake-google.mjs`, con las mismas rutas en una sola dirección.
    pub fn falso(origen: &str) -> DireccionesDeGoogle {
        DireccionesDeGoogle {
            autorizar: format!("{origen}/o/oauth2/v2/auth"),
            permisos: format!("{origen}/token"),
            revocar: format!("{origen}/revoke"),
            calendar: format!("{origen}/calendar/v3"),
        }
    }
}

/// El cliente "Colmena escritorio" del proyecto de Google. En una app de escritorio el secreto no se puede esconder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClienteDeGoogle {
    pub id: String,
    pub secreto: String,
}

/// Por qué quedó en Google un calendario que no se pudo borrar al desconectar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sobrante {
    /// No había internet.
    Offline,
    /// Google ya no daba permiso.
    Expired,
}

/// Lo que queda en la PC de la cuenta de Google, con la misma forma que en Electron.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuentaDeGoogle {
    /// El permiso que dura; `None` si Google lo dejó de aceptar: hay que volver a conectar.
    pub refresh: Option<String>,
    pub email: Option<String>,
    /// El calendario "Colmena" que creó la app en esta cuenta, cuando ya lo creó.
    pub calendar_id: Option<String>,
    /// La última vez que se cargó todo en Google.
    pub synced_at: Option<String>,
    /// Se desconectó sin poder borrar el calendario de Google.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leftover: Option<Sobrante>,
}

/// Lee lo guardado. Algo que no se entiende (por ejemplo, de una versión de prueba) cuenta como nada.
pub fn cuenta_guardada(texto: Option<&str>) -> Option<CuentaDeGoogle> {
    let valor: Value = serde_json::from_str(texto?).ok()?;
    if valor.get("refresh").is_none() {
        return None;
    }
    serde_json::from_value(valor).ok()
}

/// Dónde se guarda la cuenta. Lo cumple `google.bin`, protegido por Windows.
pub trait AlmacenDeLaCuenta: Send + Sync {
    fn cargar(&self) -> Option<CuentaDeGoogle>;
    /// `None` borra lo guardado.
    fn guardar(&self, cuenta: Option<&CuentaDeGoogle>) -> Result<(), String>;
}

impl AlmacenDeLaCuenta for ArchivoProtegido {
    fn cargar(&self) -> Option<CuentaDeGoogle> {
        let datos = self.leer()?;
        cuenta_guardada(std::str::from_utf8(&datos).ok())
    }

    fn guardar(&self, cuenta: Option<&CuentaDeGoogle>) -> Result<(), String> {
        let resultado = match cuenta {
            Some(cuenta) => self.escribir(serde_json::to_string(cuenta).map_err(|err| err.to_string())?.as_bytes()),
            None => self.borrar(),
        };
        resultado.map_err(|err| format!("No se pudo guardar la cuenta de Google: {err}"))
    }
}

/// Lo que puede salir mal al hablar con Google.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorDeGoogle {
    /// Google ya no acepta el permiso guardado: se revocó o venció. Hay que volver a conectar.
    PermisoVencido,
    /// Google Calendar respondió con un error. 401: el permiso venció o se quitó; 404: no está lo que se pidió.
    Respuesta { estado: u16, mensaje: String },
    /// No llegó respuesta: sin conexión, o Google no contestó a tiempo.
    SinConexion,
    /// Algo más: una respuesta sin lo esperado, o no se pudo guardar.
    Otro(String),
}

impl ErrorDeGoogle {
    pub fn mensaje(&self) -> String {
        match self {
            ErrorDeGoogle::PermisoVencido => "Google ya no acepta el permiso de Colmena.".into(),
            ErrorDeGoogle::Respuesta { mensaje, .. } | ErrorDeGoogle::Otro(mensaje) => mensaje.clone(),
            ErrorDeGoogle::SinConexion => "No se pudo conectar con Google.".into(),
        }
    }

    /// Google ya no acepta el permiso: se revocó o venció.
    pub fn es_permiso_vencido(&self) -> bool {
        matches!(self, ErrorDeGoogle::PermisoVencido | ErrorDeGoogle::Respuesta { estado: 401, .. })
    }
}

/// El par PKCE: `verificador` queda en la app, `reto` viaja en la dirección para autorizar.
pub fn pkce(azar: [u8; 48]) -> (String, String) {
    let verificador = URL_SAFE_NO_PAD.encode(azar);
    let reto = URL_SAFE_NO_PAD.encode(Sha256::digest(verificador.as_bytes()));
    (verificador, reto)
}

/// La dirección que se abre en el navegador para que la persona autorice a Colmena.
pub fn direccion_para_autorizar(google: &DireccionesDeGoogle, cliente: &ClienteDeGoogle, vuelta: &str, reto: &str, estado: &str) -> String {
    let parametros = form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &cliente.id)
        .append_pair("redirect_uri", vuelta)
        .append_pair("response_type", "code")
        .append_pair("scope", PERMISOS)
        .append_pair("code_challenge", reto)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", estado)
        // Sin esto Google no da el permiso que dura, y habría que autorizar cada hora.
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .finish();
    format!("{}?{parametros}", google.autorizar)
}

/// El mail de la cuenta, del `id_token` que Google da con `openid email`. Llega directo de Google por HTTPS.
fn mail_de(id_token: Option<&Value>) -> Option<String> {
    let medio = id_token?.as_str()?.split('.').nth(1)?;
    let datos: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(medio.trim_end_matches('=')).ok()?).ok()?;
    datos.get("email")?.as_str().map(str::to_string)
}

/// El permiso de Google: guarda el que dura y da uno vigente para cada pedido a Calendar.
pub struct PermisoDeGoogle<H> {
    google: DireccionesDeGoogle,
    cliente: ClienteDeGoogle,
    almacen: Box<dyn AlmacenDeLaCuenta>,
    http: Arc<H>,
    reloj: RelojLocal,
    /// El permiso corto vigente; Google lo da por una hora.
    corto: Mutex<Option<(String, DateTime<Local>)>>,
}

impl<H: Http> PermisoDeGoogle<H> {
    pub fn new(google: DireccionesDeGoogle, cliente: ClienteDeGoogle, almacen: Box<dyn AlmacenDeLaCuenta>, http: Arc<H>, reloj: RelojLocal) -> Self {
        PermisoDeGoogle { google, cliente, almacen, http, reloj, corto: Mutex::default() }
    }

    pub fn google(&self) -> &DireccionesDeGoogle {
        &self.google
    }

    pub fn cliente(&self) -> &ClienteDeGoogle {
        &self.cliente
    }

    /// La cuenta guardada; `None` si no hay ninguna.
    pub fn cuenta(&self) -> Option<CuentaDeGoogle> {
        self.almacen.cargar()
    }

    /// Cambia algo de la cuenta guardada. Sin cuenta, no hace nada.
    pub fn actualizar(&self, cambio: impl FnOnce(&mut CuentaDeGoogle)) -> Result<(), ErrorDeGoogle> {
        let Some(mut cuenta) = self.almacen.cargar() else { return Ok(()) };
        cambio(&mut cuenta);
        self.almacen.guardar(Some(&cuenta)).map_err(ErrorDeGoogle::Otro)
    }

    /// Cambia el código que llegó al autorizar por los permisos, y guarda el que dura con la cuenta.
    pub async fn canjear(&self, codigo: &str, verificador: &str, vuelta: &str) -> Result<(), ErrorDeGoogle> {
        let respuesta = self
            .pedir_permiso(&[("grant_type", "authorization_code"), ("code", codigo), ("code_verifier", verificador), ("redirect_uri", vuelta)])
            .await?;
        let Some(refresh) = respuesta.get("refresh_token").and_then(Value::as_str) else {
            return Err(ErrorDeGoogle::Otro("Google no devolvió un permiso que dure.".into()));
        };
        let anterior = self.almacen.cargar();
        let email = mail_de(respuesta.get("id_token"));
        // Volver a conectar la misma cuenta sigue con su calendario; otra cuenta arma el suyo.
        let calendar_id = anterior.filter(|a| a.email == email).and_then(|a| a.calendar_id);
        let cuenta = CuentaDeGoogle { refresh: Some(refresh.into()), email, calendar_id, synced_at: None, leftover: None };
        self.almacen.guardar(Some(&cuenta)).map_err(ErrorDeGoogle::Otro)?;
        self.recordar(&respuesta)?;
        Ok(())
    }

    /// Un permiso vigente; si venció, pide otro con el que dura.
    pub async fn vigente(&self) -> Result<String, ErrorDeGoogle> {
        if let Some((permiso, hasta)) = self.corto.lock().unwrap().clone() {
            if (self.reloj)() < hasta {
                return Ok(permiso);
            }
        }
        let Some(refresh) = self.almacen.cargar().and_then(|c| c.refresh) else { return Err(ErrorDeGoogle::PermisoVencido) };
        let respuesta = self.pedir_permiso(&[("grant_type", "refresh_token"), ("refresh_token", &refresh)]).await?;
        self.recordar(&respuesta)
    }

    /// Desconectar: se le avisa a Google que el permiso ya no sirve y se borra de la PC. Con `sobrante`, queda anotado
    /// que el calendario `calendar_id` no se pudo borrar, para avisarlo en Cuenta y para que volver a conectar la misma
    /// cuenta lo siga usando en vez de armar otro.
    pub async fn desconectar(&self, sobrante: Option<Sobrante>, calendar_id: Option<String>) -> Result<(), ErrorDeGoogle> {
        let cuenta = self.almacen.cargar();
        let refresh = cuenta.as_ref().and_then(|c| c.refresh.clone());
        *self.corto.lock().unwrap() = None;
        let queda = match (sobrante, cuenta) {
            (Some(sobrante), Some(cuenta)) => {
                Some(CuentaDeGoogle { refresh: None, email: cuenta.email, calendar_id, synced_at: None, leftover: Some(sobrante) })
            }
            _ => None,
        };
        self.almacen.guardar(queda.as_ref()).map_err(ErrorDeGoogle::Otro)?;
        let Some(refresh) = refresh else { return Ok(()) };
        // Si no hay conexión, igual queda desconectada en esta PC; el permiso se puede quitar desde la cuenta de Google.
        let cuerpo = form_urlencoded::Serializer::new(String::new()).append_pair("token", &refresh).finish();
        let _ = self.http.pedir(formulario(&self.google.revocar, cuerpo)).await;
        Ok(())
    }

    async fn pedir_permiso(&self, parametros: &[(&str, &str)]) -> Result<Value, ErrorDeGoogle> {
        let cuerpo = form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", &self.cliente.id)
            .append_pair("client_secret", &self.cliente.secreto)
            .extend_pairs(parametros)
            .finish();
        let respuesta = self.http.pedir(formulario(&self.google.permisos, cuerpo)).await.map_err(|_| ErrorDeGoogle::SinConexion)?;
        let datos: Value = serde_json::from_slice(&respuesta.cuerpo).unwrap_or(Value::Null);
        if respuesta.estado < 400 {
            return Ok(datos);
        }
        // invalid_grant: el permiso guardado se revocó o venció.
        if datos.get("error").and_then(Value::as_str) == Some("invalid_grant") {
            *self.corto.lock().unwrap() = None;
            // Se borra solo el permiso: la cuenta y su calendario quedan, para "Permiso vencido" y para volver a conectar.
            if parametros.contains(&("grant_type", "refresh_token")) {
                self.actualizar(|cuenta| cuenta.refresh = None)?;
            }
            return Err(ErrorDeGoogle::PermisoVencido);
        }
        Err(ErrorDeGoogle::Otro(format!("Google respondió {} al pedir el permiso.", respuesta.estado)))
    }

    fn recordar(&self, respuesta: &Value) -> Result<String, ErrorDeGoogle> {
        let Some(permiso) = respuesta.get("access_token").and_then(Value::as_str) else {
            return Err(ErrorDeGoogle::Otro("Google no devolvió un permiso.".into()));
        };
        let segundos = respuesta.get("expires_in").and_then(Value::as_f64).unwrap_or(3600.0);
        // Un minuto antes, para no usarlo justo cuando vence.
        let hasta = (self.reloj)() + TimeDelta::milliseconds(((segundos - 60.0) * 1000.0) as i64);
        *self.corto.lock().unwrap() = Some((permiso.to_string(), hasta));
        Ok(permiso.to_string())
    }
}

fn formulario(url: &str, cuerpo: String) -> PedidoHttp {
    PedidoHttp {
        metodo: Metodo::Post,
        url: url.to_string(),
        cabeceras: vec![("Content-Type", "application/x-www-form-urlencoded".into())],
        cuerpo: Some(cuerpo),
    }
}

#[cfg(test)]
pub(crate) mod tests;
