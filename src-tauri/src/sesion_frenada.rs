//! La sesión de MIeL con el freno de emergencia en el medio, como `src/core/brake/braked-session.ts`:
//! todo pedido le pide permiso al freno antes de salir y le informa cómo le fue. Si el freno salta con
//! un pedido en camino, lo corta. Cada pedido queda anotado en el registro local, si hay uno.

use std::future::pending;
use std::io;
use std::sync::{Arc, Mutex};

use tokio_util::sync::CancellationToken;

use crate::freno::{self, EstadoDelFreno, Freno};
use crate::panel::iso;
use crate::sesion::{ErrorDeMiel, Metodo, Pedido, Respuesta, SesionMiel};

/// Por donde salen los pedidos: la sesión de MIeL, o una de mentira en los tests.
pub(crate) trait Canal {
    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel>;
    /// ¿Hay una página abierta, como en una pestaña?
    fn hay_pagina_abierta(&self) -> bool;
}

/// Lo que el servicio de sesión necesita de la sesión, además de pedir: sus cookies y a qué MIeL apunta.
pub(crate) trait SesionDeMiel: Canal {
    fn tiene_cookies(&self) -> bool;
    /// Guarda las cookies para la próxima vez que se abra la app.
    fn guardar(&self) -> io::Result<()>;
    /// Borra las cookies de la memoria y del disco, y cierra la página abierta.
    fn borrar(&mut self) -> io::Result<()>;
    /// Cambia de MIeL. Se llama antes de entrar, nunca con un pedido en curso.
    fn cambiar_origen(&mut self, origen: &str);
}

impl Canal for SesionMiel {
    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel> {
        SesionMiel::pedir(self, pedido).await
    }

    fn hay_pagina_abierta(&self) -> bool {
        self.pagina_abierta().is_some()
    }
}

impl SesionDeMiel for SesionMiel {
    fn tiene_cookies(&self) -> bool {
        SesionMiel::tiene_cookies(self)
    }

    fn guardar(&self) -> io::Result<()> {
        SesionMiel::guardar(self)
    }

    fn borrar(&mut self) -> io::Result<()> {
        SesionMiel::borrar(self)
    }

    fn cambiar_origen(&mut self, origen: &str) {
        SesionMiel::cambiar_origen(self, origen);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorDePedido {
    Miel(ErrorDeMiel),
    /// El freno no dejó salir el pedido, o lo cortó en camino.
    Frenado(String),
    /// Lo cortó quien lo pidió, por ejemplo al cerrar la app.
    Cancelado,
    /// MIeL respondió algo que no se esperaba.
    Inesperada(String),
}

impl ErrorDePedido {
    pub fn mensaje(&self) -> String {
        match self {
            ErrorDePedido::Miel(err) => err.mensaje().to_string(),
            ErrorDePedido::Frenado(motivo) | ErrorDePedido::Inesperada(motivo) => motivo.clone(),
            ErrorDePedido::Cancelado => "Se canceló el pedido a MIeL".to_string(),
        }
    }
}

/// Cómo terminó un pedido, para el registro (`RequestResult` de Electron).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Final {
    Ok,
    /// Respondió con un error (400 o más).
    Error,
    /// No se pudo abrir la conexión.
    SinConexion,
    /// No respondió a tiempo.
    SinRespuesta,
    /// La conexión se cortó sin respuesta.
    ConexionCortada,
    /// El freno no lo dejó salir.
    Frenado,
    /// Lo cortó el freno o quien lo pidió.
    Cortado,
}

impl Final {
    pub fn texto(self) -> &'static str {
        match self {
            Final::Ok => "ok",
            Final::Error => "error",
            Final::SinConexion => "sin conexión",
            Final::SinRespuesta => "sin respuesta",
            Final::ConexionCortada => "conexión cortada",
            Final::Frenado => "frenada",
            Final::Cortado => "cortada",
        }
    }
}

/// Una entrada del registro local de pedidos (`RequestLogEntry`). Nunca lleva el formulario: ahí viaja
/// la contraseña.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anotacion {
    /// Cuándo terminó, como texto ISO.
    pub hora: String,
    pub metodo: Metodo,
    /// La ruta pedida, sin parámetros.
    pub pagina: String,
    pub resultado: Final,
    pub estado: Option<u16>,
}

/// El registro local de cada pedido, para revisar después qué hizo saltar el freno. Lo que no se pueda
/// anotar no cambia lo que pasa con el pedido.
pub trait Registro: Send {
    fn anotar(&mut self, anotacion: Anotacion);
    /// Empieza a juntar las anotaciones hasta `guardar_lo_juntado`, como `hold`: se usa durante una vuelta.
    fn juntar(&mut self) {}
    /// Guarda lo juntado y vuelve a guardar cada anotación enseguida, como `flush`.
    fn guardar_lo_juntado(&mut self) {}
}

pub struct SesionFrenada<C> {
    canal: C,
    freno: Arc<Mutex<Freno>>,
    registro: Option<Box<dyn Registro>>,
}

/// En qué terminó la espera de un pedido que salió.
enum Espera {
    CortadoPorElFreno,
    Cancelado,
    Respondido(Result<Respuesta, ErrorDeMiel>),
}

impl<C: Canal> SesionFrenada<C> {
    pub fn new(canal: C, freno: Arc<Mutex<Freno>>) -> SesionFrenada<C> {
        SesionFrenada { canal, freno, registro: None }
    }

    /// Anota cada pedido en `registro`.
    pub fn con_registro(mut self, registro: Box<dyn Registro>) -> SesionFrenada<C> {
        self.registro = Some(registro);
        self
    }

    /// Durante una vuelta, el registro junta las anotaciones y las guarda al terminar.
    pub fn juntar_el_registro(&mut self) {
        if let Some(registro) = self.registro.as_mut() {
            registro.juntar();
        }
    }

    pub fn guardar_el_registro(&mut self) {
        if let Some(registro) = self.registro.as_mut() {
            registro.guardar_lo_juntado();
        }
    }

    pub fn canal(&mut self) -> &mut C {
        &mut self.canal
    }

    /// Pide permiso al freno, manda el pedido y le informa cómo le fue. Si `cancelar` se corta, el
    /// pedido se deja de esperar y no cuenta como error de MIeL.
    pub async fn pedir(
        &mut self,
        pedido: &Pedido,
        clase: freno::Clase,
        cancelar: Option<&CancellationToken>,
    ) -> Result<Respuesta, ErrorDePedido> {
        // La señal se toma antes de pedir permiso: si el freno salta mientras tanto, queda cortada.
        let (corte, admitido) = {
            let mut freno = self.freno.lock().unwrap();
            let corte = freno.senal();
            (corte, freno.admitir(&pedido.ruta, clase))
        };
        if let Err(err) = admitido {
            self.anotar(pedido, Final::Frenado, None);
            return Err(ErrorDePedido::Frenado(err.0));
        }
        if corte.is_cancelled() {
            self.anotar(pedido, Final::Frenado, None);
            return Err(self.cortado());
        }

        let cancelado = async {
            match cancelar {
                Some(cancelar) => cancelar.cancelled().await,
                None => pending().await,
            }
        };
        // Una entrega pide permiso como todas, pero una vez en camino el freno ya no la corta: cortarla la
        // deja a medio subir.
        let cortado_por_el_freno = async {
            match &pedido.subida {
                Some(_) => pending().await,
                None => corte.cancelled().await,
            }
        };
        let espera = tokio::select! {
            biased;
            () = cortado_por_el_freno => Espera::CortadoPorElFreno,
            _ = cancelado => Espera::Cancelado,
            resultado = self.canal.pedir(pedido) => Espera::Respondido(resultado),
        };

        let resultado = match espera {
            Espera::CortadoPorElFreno => {
                self.anotar(pedido, Final::Cortado, None);
                return Err(self.cortado());
            }
            Espera::Cancelado => {
                self.anotar(pedido, Final::Cortado, None);
                return Err(ErrorDePedido::Cancelado);
            }
            Espera::Respondido(resultado) => resultado,
        };
        let registrado = match &resultado {
            Ok(respuesta) => freno::Resultado::Estado(respuesta.estado),
            Err(_) => freno::Resultado::Fallo,
        };
        self.freno.lock().unwrap().registrar(registrado);
        match resultado {
            Ok(respuesta) => {
                let final_ = if respuesta.estado < 400 { Final::Ok } else { Final::Error };
                self.anotar(pedido, final_, Some(respuesta.estado));
                Ok(respuesta)
            }
            Err(err) => {
                let final_ = match err {
                    ErrorDeMiel::Red => Final::SinConexion,
                    ErrorDeMiel::SinRespuesta | ErrorDeMiel::SubidaSinRespuesta => Final::SinRespuesta,
                    ErrorDeMiel::Cortada => Final::ConexionCortada,
                };
                self.anotar(pedido, final_, None);
                Err(ErrorDePedido::Miel(err))
            }
        }
    }

    fn anotar(&mut self, pedido: &Pedido, resultado: Final, estado: Option<u16>) {
        let Some(registro) = self.registro.as_mut() else { return };
        registro.anotar(Anotacion {
            hora: iso(chrono::Utc::now().fixed_offset()),
            metodo: pedido.metodo,
            pagina: pedido.ruta.split('?').next().unwrap_or(&pedido.ruta).to_string(),
            resultado,
            estado,
        });
    }

    fn cortado(&self) -> ErrorDePedido {
        let motivo = match self.freno.lock().unwrap().estado() {
            EstadoDelFreno::Frenado { motivo, .. } | EstadoDelFreno::Esperando { motivo, .. } => {
                format!("Freno de emergencia activado: {motivo}")
            }
            EstadoDelFreno::EnMarcha => "Freno de emergencia activado".to_string(),
        };
        ErrorDePedido::Frenado(motivo)
    }
}

#[cfg(test)]
mod tests;
