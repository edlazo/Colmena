//! Lo que se le pide a MIeL, como `src/core/miel/client.ts`: entrar, consultar si la sesión sigue viva,
//! abrir las páginas que lee la vuelta, mandar una entrega y escribir mensajes. Cada pedido pasa por el freno de
//! emergencia.

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::chrome::Ajax;
use crate::freno::{Clase, RUTA_DE_INGRESO};
use crate::paginas::{
    self, BandejaDeEntrada, CarpetaMaterial, Comision, Docente, ErrorDePagina, Evento, MensajeCompleto, MensajeEnviado,
    MensajeEnviadoCompleto, PaginaDeEntrega, PasoHistorial, Practica, PublicacionForo, Respuesta as RespuestaAMensaje, TemaForo,
};
use crate::sesion::{Metodo, Pedido, Respuesta};
use crate::sesion_frenada::{Canal, ErrorDePedido, SesionFrenada};
use crate::subida::Subida;

const PORTADA: &str = "/";
const SESION_VIVA: &str = "/principal/event/isLogged/";
const PAGINA_PRINCIPAL: &str = "/principal/interno/";
const CALENDARIO: &str = "/calendario/calendario/";

/// La página principal: las comisiones y el nombre de la persona, como lo escribe MIeL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaginaPrincipal {
    pub comisiones: Vec<Comision>,
    /// `None` si MIeL no lo muestra.
    pub nombre: Option<String>,
}

/// Por qué no se pudo leer una página: el pedido no salió o no volvió, o la página no es la esperada.
#[derive(Debug, PartialEq, Eq)]
pub enum ErrorDeLectura {
    Pedido(ErrorDePedido),
    Pagina(ErrorDePagina),
}

impl ErrorDeLectura {
    pub fn mensaje(&self) -> String {
        match self {
            ErrorDeLectura::Pedido(err) => err.mensaje(),
            ErrorDeLectura::Pagina(err) => err.to_string(),
        }
    }

    /// El freno no dejó salir el pedido o lo cortó: frena toda la vuelta, no solo esa sección.
    pub fn es_del_freno(&self) -> bool {
        matches!(self, ErrorDeLectura::Pedido(ErrorDePedido::Frenado(_)))
    }

    /// Con la sesión vencida, MIeL a veces muestra el ingreso y a veces otra página.
    pub fn puede_ser_la_sesion_vencida(&self) -> bool {
        matches!(self, ErrorDeLectura::Pagina(_))
    }
}

impl From<ErrorDePedido> for ErrorDeLectura {
    fn from(err: ErrorDePedido) -> Self {
        ErrorDeLectura::Pedido(err)
    }
}

impl From<ErrorDePagina> for ErrorDeLectura {
    fn from(err: ErrorDePagina) -> Self {
        ErrorDeLectura::Pagina(err)
    }
}

type Lectura<T> = Result<T, ErrorDeLectura>;

/// Las páginas que lee la vuelta (`MielPages` en `src/core/sync/round.ts`): las de MIeL, o unas de mentira
/// en los tests. Si `cancelar` se corta, el pedido se deja de esperar.
pub(crate) trait PaginasDeMiel {
    async fn pagina_principal(&mut self, cancelar: &CancellationToken) -> Lectura<PaginaPrincipal>;
    /// Primera página de la bandeja de entrada. Listarla no marca ningún mensaje como leído.
    async fn bandeja(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<BandejaDeEntrada>;
    async fn temas(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<TemaForo>>;
    async fn practicas(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<Practica>>;
    /// Historial de entregas y correcciones de una práctica.
    async fn practica(&mut self, comision_id: &str, practica_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<PasoHistorial>>;
    async fn calendario(&mut self, cancelar: &CancellationToken) -> Lectura<Vec<Evento>>;
    /// Lista del material de una comisión. Leerla no baja ni marca nada.
    async fn material(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<CarpetaMaterial>>;
    /// Abre un mensaje. En MIeL queda marcado como leído.
    async fn mensaje(&mut self, comision_id: &str, mensaje_id: &str, cancelar: &CancellationToken) -> Lectura<MensajeCompleto>;
    /// Abre un tema del foro con todas sus publicaciones. En MIeL queda marcado como leído.
    async fn tema(&mut self, comision_id: &str, tema_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<PublicacionForo>>;
}

impl<C: Canal> PaginasDeMiel for ClienteMiel<C> {
    async fn pagina_principal(&mut self, cancelar: &CancellationToken) -> Lectura<PaginaPrincipal> {
        let html = self.abrir(PAGINA_PRINCIPAL.to_string(), cancelar).await?;
        Ok(PaginaPrincipal { comisiones: paginas::pagina_principal(&html)?, nombre: paginas::nombre_de_usuario(&html) })
    }

    async fn bandeja(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<BandejaDeEntrada> {
        let html = self.abrir(format!("/mensajeria/entrada/comision/{comision_id}"), cancelar).await?;
        Ok(paginas::bandeja_de_entrada(&html)?)
    }

    async fn temas(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<TemaForo>> {
        let html = self.abrir(format!("/forov2/temas/comision/{comision_id}"), cancelar).await?;
        Ok(paginas::temas_del_foro(&html)?)
    }

    async fn practicas(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<Practica>> {
        let html = self.abrir(format!("/portafolio/practicas/comision/{comision_id}"), cancelar).await?;
        Ok(paginas::practicas(&html)?)
    }

    async fn practica(&mut self, comision_id: &str, practica_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<PasoHistorial>> {
        let html = self.abrir(format!("/portafolio/entregas/comision/{comision_id}/id/{practica_id}"), cancelar).await?;
        Ok(paginas::practica(&html)?)
    }

    async fn calendario(&mut self, cancelar: &CancellationToken) -> Lectura<Vec<Evento>> {
        let html = self.abrir(CALENDARIO.to_string(), cancelar).await?;
        Ok(paginas::calendario(&html)?)
    }

    async fn material(&mut self, comision_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<CarpetaMaterial>> {
        let html = self.abrir(format!("/contenido/archivos/comision/{comision_id}"), cancelar).await?;
        Ok(paginas::material(&html)?)
    }

    async fn mensaje(&mut self, comision_id: &str, mensaje_id: &str, cancelar: &CancellationToken) -> Lectura<MensajeCompleto> {
        let ruta = format!("/mensajeria/verEntrada/comision/{comision_id}/pag/1/from/entrada/id/{mensaje_id}");
        Ok(paginas::mensaje(&self.abrir(ruta, cancelar).await?)?)
    }

    async fn tema(&mut self, comision_id: &str, tema_id: &str, cancelar: &CancellationToken) -> Lectura<Vec<PublicacionForo>> {
        let html = self.abrir(format!("/forov2/mensajes/comision/{comision_id}/tema/{tema_id}"), cancelar).await?;
        Ok(paginas::publicaciones(&html)?)
    }
}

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
            subida: None,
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
        let pedido = Pedido { metodo: Metodo::Get, ruta, formulario: None, ajax: Some(Ajax::Cualquiera), bajada: false, subida: None };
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

    /// El formulario de entrega de una práctica, que está en la misma página que su historial, y cuántas
    /// entregas muestra ese historial: después de entregar tiene que haber una más.
    pub async fn pagina_de_entrega(&mut self, comision_id: &str, practica_id: &str) -> Lectura<PaginaDeEntrega> {
        let html = self.abrir_a_mano(format!("/portafolio/entregas/comision/{comision_id}/id/{practica_id}")).await?;
        Ok(paginas::pagina_de_entrega(&html)?)
    }

    /// Manda una entrega: el formulario "Nueva entrega" con su archivo, como lo envía el navegador. Una sola
    /// vez: si falla, no se sabe si llegó y no se vuelve a mandar. Que la respuesta sea una página de MIeL no
    /// prueba que haya llegado; para eso hay que volver a leer la práctica.
    pub async fn entregar(&mut self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        let ruta = format!("/portafolio/event/nuevaEntrega/comision/{comision_id}");
        let pedido = Pedido { metodo: Metodo::Post, ruta, formulario: None, ajax: None, bajada: false, subida: Some(subida) };
        let respuesta = self.sesion.pedir(&pedido, Clase::Manual, None).await?;
        if !(200..300).contains(&respuesta.estado) {
            return Err(ErrorDePedido::Inesperada(format!("MIeL respondió {} a la entrega", respuesta.estado)));
        }
        if paginas::es_pagina_de_ingreso(&respuesta.cuerpo) {
            return Err(ErrorDePedido::Inesperada("MIeL respondió a la entrega con la página de ingreso".into()));
        }
        Ok(())
    }

    /// Baja un archivo del material, como al tocar su enlace. Con la sesión vencida, MIeL manda la página de
    /// ingreso en vez del archivo: eso se avisa como sesión vencida, no se guarda como si fuera el archivo.
    pub async fn bajar(&mut self, ruta: &str, clase: Clase, cancelar: &CancellationToken) -> Lectura<Vec<u8>> {
        if !ruta.starts_with("/contenido/event/descargarElemento/") || ruta.contains("..") {
            return Err(ErrorDePedido::Inesperada("La dirección del archivo no es de MIeL".into()).into());
        }
        let pedido = Pedido { metodo: Metodo::Get, ruta: ruta.into(), formulario: None, ajax: None, bajada: true, subida: None };
        let respuesta = self.sesion.pedir(&pedido, clase, Some(cancelar)).await?;
        if respuesta.estado != 200 {
            return Err(ErrorDePedido::Inesperada(format!("MIeL respondió {} al bajar el archivo", respuesta.estado)).into());
        }
        let bytes = respuesta.bytes.unwrap_or_default();
        if es_html(&bytes) && paginas::es_pagina_de_ingreso(&String::from_utf8_lossy(&bytes)) {
            return Err(ErrorDePagina::SinSesion.into());
        }
        Ok(bytes)
    }

    /// El aviso que manda la página de MIeL al abrir un link o un video: así queda marcado como visto, igual que
    /// desde el navegador. Lo pide el usuario, no la sincronización.
    pub async fn marcar_abierto(&mut self, comision_id: &str, id: &str) -> Result<(), ErrorDePedido> {
        let ruta = format!("/contenido/event/marcarElementoDescargadoAjax/comision/{comision_id}?id={id}");
        let pedido = Pedido { metodo: Metodo::Get, ruta, formulario: None, ajax: Some(Ajax::Cualquiera), bajada: false, subida: None };
        let respuesta = self.sesion.pedir(&pedido, Clase::Manual, None).await?;
        if respuesta.estado != 200 {
            return Err(ErrorDePedido::Inesperada(format!("MIeL respondió {} al marcar el material como visto", respuesta.estado)));
        }
        Ok(())
    }

    /// Las prácticas de una comisión, cuando las pide el usuario (por ejemplo, al comprobar una entrega) y no
    /// la sincronización: no cuentan para los límites de la vuelta en curso.
    pub async fn practicas_a_mano(&mut self, comision_id: &str) -> Lectura<Vec<Practica>> {
        let html = self.abrir_a_mano(format!("/portafolio/practicas/comision/{comision_id}")).await?;
        Ok(paginas::practicas(&html)?)
    }

    /// El historial de una práctica, cuando lo pide el usuario.
    pub async fn practica_a_mano(&mut self, comision_id: &str, practica_id: &str) -> Lectura<Vec<PasoHistorial>> {
        let html = self.abrir_a_mano(format!("/portafolio/entregas/comision/{comision_id}/id/{practica_id}")).await?;
        Ok(paginas::practica(&html)?)
    }

    /// En un navegador, el formulario y las consultas salen siempre desde una página ya cargada. La
    /// portada también es la que entrega la cookie de sesión. Si la portada no carga, no se manda nada más.
    async fn abrir_la_portada_si_no_hay_pagina(&mut self) -> Result<(), ErrorDePedido> {
        if self.sesion.canal().hay_pagina_abierta() {
            return Ok(());
        }
        let pedido = Pedido { metodo: Metodo::Get, ruta: PORTADA.into(), formulario: None, ajax: None, bajada: false, subida: None };
        let respuesta = self.pedir(&pedido).await?;
        if !(200..300).contains(&respuesta.estado) {
            return Err(ErrorDePedido::Inesperada(format!("La portada de MIeL respondió {}", respuesta.estado)));
        }
        Ok(())
    }

    /// Navega a una página de MIeL y devuelve su HTML, como lo pide la sincronización.
    async fn abrir(&mut self, ruta: String, cancelar: &CancellationToken) -> Result<String, ErrorDePedido> {
        let pedido = Pedido { metodo: Metodo::Get, ruta, formulario: None, ajax: None, bajada: false, subida: None };
        let respuesta = self.sesion.pedir(&pedido, Clase::Vuelta, Some(cancelar)).await?;
        if respuesta.estado != 200 {
            return Err(ErrorDePedido::Inesperada(format!("MIeL respondió {} al abrir {}", respuesta.estado, pedido.ruta)));
        }
        Ok(respuesta.cuerpo)
    }

    /// Navega a una página de MIeL que pidió el usuario y devuelve su HTML.
    async fn abrir_a_mano(&mut self, ruta: String) -> Result<String, ErrorDePedido> {
        let pedido = Pedido { metodo: Metodo::Get, ruta, formulario: None, ajax: None, bajada: false, subida: None };
        let respuesta = self.sesion.pedir(&pedido, Clase::Manual, None).await?;
        if respuesta.estado != 200 {
            return Err(ErrorDePedido::Inesperada(format!("MIeL respondió {} al abrir {}", respuesta.estado, pedido.ruta)));
        }
        Ok(respuesta.cuerpo)
    }

    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDePedido> {
        self.sesion.pedir(pedido, Clase::Vuelta, None).await
    }
}

/// Escribir mensajes: lo que se lee para armarlos y comprobarlos, y el envío.
impl<C: Canal> ClienteMiel<C> {
    /// Lo que hace falta para responder un mensaje, que está en la página del mensaje abierto.
    /// `None` si el mensaje no se puede responder.
    pub async fn formulario_de_respuesta(&mut self, comision_id: &str, mensaje_id: &str) -> Lectura<Option<RespuestaAMensaje>> {
        let html = self.abrir_a_mano(format!("/mensajeria/verEntrada/comision/{comision_id}/pag/1/from/entrada/id/{mensaje_id}")).await?;
        Ok(paginas::formulario_de_respuesta(&html)?)
    }

    /// Los docentes a los que se les puede escribir en una comisión, de la página Redactar.
    pub async fn docentes_para_redactar(&mut self, comision_id: &str) -> Lectura<Vec<Docente>> {
        let html = self.abrir_a_mano(format!("/mensajeria/redactar/comision/{comision_id}")).await?;
        Ok(paginas::formulario_de_redactar(&html)?)
    }

    /// La primera página de la bandeja de enviados, para comprobar que un mensaje salió.
    #[allow(dead_code)] // La usa la comprobación de los mensajes, que va en su propio PR.
    pub async fn enviados(&mut self, comision_id: &str) -> Lectura<Vec<MensajeEnviado>> {
        let html = self.abrir_a_mano(format!("/mensajeria/salida/comision/{comision_id}")).await?;
        Ok(paginas::enviados(&html)?)
    }

    /// Un mensaje enviado abierto, para comparar su texto con el que se mandó.
    #[allow(dead_code)] // La usa la comprobación de los mensajes, que va en su propio PR.
    pub async fn enviado(&mut self, comision_id: &str, id: &str) -> Lectura<MensajeEnviadoCompleto> {
        let html = self.abrir_a_mano(format!("/mensajeria/verSalida/comision/{comision_id}/pag/1/from/salida/id/{id}")).await?;
        Ok(paginas::enviado(&html)?)
    }

    /// Manda una respuesta, armada con `escritura::respuesta`. Una sola vez, como una entrega: si falla, no
    /// se sabe si salió, y solo la bandeja de enviados lo dice.
    pub async fn responder(&mut self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.mandar_mensaje(format!("/mensajeria/event/enviarRespuesta/comision/{comision_id}"), subida).await
    }

    /// Manda un mensaje nuevo, armado con `escritura::mensaje_nuevo`. Una sola vez, como `responder`.
    pub async fn redactar(&mut self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.mandar_mensaje(format!("/mensajeria/event/enviarMensaje/comision/{comision_id}"), subida).await
    }

    async fn mandar_mensaje(&mut self, ruta: String, subida: Subida) -> Result<(), ErrorDePedido> {
        let pedido = Pedido { metodo: Metodo::Post, ruta, formulario: None, ajax: None, bajada: false, subida: Some(subida) };
        let respuesta = self.sesion.pedir(&pedido, Clase::Manual, None).await?;
        if !(200..300).contains(&respuesta.estado) {
            return Err(ErrorDePedido::Inesperada(format!("MIeL respondió {} al mensaje", respuesta.estado)));
        }
        if paginas::es_pagina_de_ingreso(&respuesta.cuerpo) {
            return Err(ErrorDePedido::Inesperada("MIeL respondió al mensaje con la página de ingreso".into()));
        }
        Ok(())
    }
}

/// ¿Empieza como una página? Con mirar el principio alcanza.
fn es_html(bytes: &[u8]) -> bool {
    let principio = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    principio.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').starts_with('<')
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
