//! Lo que se le pide a MIeL para entrar, como `login` e `isLogged` de `src/core/miel/client.ts`. Cada
//! pedido pasa por el freno de emergencia.

use serde_json::Value;

use crate::chrome::Ajax;
use crate::freno::{Clase, RUTA_DE_INGRESO};
use crate::sesion::{Metodo, Pedido, Respuesta};
use crate::sesion_frenada::{Canal, ErrorDePedido, SesionFrenada};

const PORTADA: &str = "/";
const SESION_VIVA: &str = "/principal/event/isLogged/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultadoDeIngreso {
    Aceptado,
    /// MIeL rechazó el usuario o la contraseña.
    Rechazado,
    /// MIeL informó que el usuario está bloqueado.
    Bloqueado,
}

pub struct ClienteMiel<C> {
    sesion: SesionFrenada<C>,
}

impl<C: Canal> ClienteMiel<C> {
    pub fn new(sesion: SesionFrenada<C>) -> ClienteMiel<C> {
        ClienteMiel { sesion }
    }

    pub fn sesion(&mut self) -> &mut SesionFrenada<C> {
        &mut self.sesion
    }

    /// Hace un único intento de inicio de sesión. Nunca reintenta: repetir un intento rechazado puede
    /// bloquear la cuenta.
    pub async fn ingresar(&mut self, usuario: &str, clave: &str) -> Result<ResultadoDeIngreso, ErrorDePedido> {
        self.abrir_la_portada_si_no_hay_pagina().await?;

        let formulario = [("usuario", usuario), ("clave", clave), ("recordar", "on")];
        let pedido = Pedido {
            metodo: Metodo::Post,
            ruta: RUTA_DE_INGRESO.to_string(),
            formulario: Some(formulario.iter().map(|(campo, valor)| (campo.to_string(), valor.to_string())).collect()),
            ajax: Some(Ajax::Json),
            bajada: false,
        };
        let respuesta = self.pedir(&pedido).await?;
        if respuesta.estado != 200 {
            return Err(ErrorDePedido::Inesperada(format!("El inicio de sesión respondió {}", respuesta.estado)));
        }
        match estado_del_ingreso(&respuesta.cuerpo) {
            Some(0) => Ok(ResultadoDeIngreso::Aceptado),
            Some(1 | 2) => Ok(ResultadoDeIngreso::Rechazado),
            Some(3) => Ok(ResultadoDeIngreso::Bloqueado),
            _ => Err(ErrorDePedido::Inesperada("El inicio de sesión devolvió un estado desconocido".into())),
        }
    }

    /// ¿Sigue viva la sesión? La sesión de MIeL vence sola de un día para el otro.
    pub async fn sesion_viva(&mut self) -> Result<bool, ErrorDePedido> {
        self.abrir_la_portada_si_no_hay_pagina().await?;

        // El sitio hace esta consulta con `cache: false`, que agrega la hora a la dirección.
        let ruta = format!("{SESION_VIVA}?_={}", chrono::Utc::now().timestamp_millis());
        let pedido = Pedido { metodo: Metodo::Get, ruta, formulario: None, ajax: Some(Ajax::Cualquiera), bajada: false };
        let respuesta = self.pedir(&pedido).await?;
        if respuesta.estado != 200 {
            return Err(ErrorDePedido::Inesperada(format!("La consulta de sesión respondió {}", respuesta.estado)));
        }
        match respuesta.cuerpo.trim() {
            "1" => Ok(true),
            "0" => Ok(false),
            _ => Err(ErrorDePedido::Inesperada("La consulta de sesión devolvió algo inesperado".into())),
        }
    }

    /// En un navegador, el formulario y las consultas salen siempre desde una página ya cargada. La
    /// portada también es la que entrega la cookie de sesión. Si la portada no carga, no se manda nada más.
    async fn abrir_la_portada_si_no_hay_pagina(&mut self) -> Result<(), ErrorDePedido> {
        if self.sesion.canal().pagina_abierta().is_some() {
            return Ok(());
        }
        let pedido = Pedido { metodo: Metodo::Get, ruta: PORTADA.into(), formulario: None, ajax: None, bajada: false };
        let respuesta = self.pedir(&pedido).await?;
        if !(200..300).contains(&respuesta.estado) {
            return Err(ErrorDePedido::Inesperada(format!("La portada de MIeL respondió {}", respuesta.estado)));
        }
        Ok(())
    }

    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDePedido> {
        self.sesion.pedir(pedido, Clase::Vuelta, None).await
    }
}

/// El `estado` de la respuesta al inicio de sesión, leído como `Number()` de JavaScript. `None` si la
/// respuesta no es JSON, no lo trae o no es un entero.
fn estado_del_ingreso(cuerpo: &str) -> Option<i64> {
    let datos: Value = serde_json::from_str(cuerpo).ok()?;
    let numero = match datos.as_object()?.get("estado")? {
        Value::Number(numero) => numero.as_f64()?,
        Value::String(texto) if texto.trim().is_empty() => 0.0,
        Value::String(texto) => texto.trim().parse().ok()?,
        Value::Bool(verdadero) => f64::from(u8::from(*verdadero)),
        Value::Null => 0.0,
        _ => return None,
    };
    (numero.fract() == 0.0).then_some(numero as i64)
}

#[cfg(test)]
mod tests;
