//! Escribirle a MIeL: responder un mensaje recibido y redactar uno nuevo, solo a docentes. Se hace en el momento,
//! fuera de las vueltas, y antes de mandar se revisa contra MIeL a quién se le escribe.
//!
//! Los formularios salen como los manda Chrome desde la página, en `multipart/form-data` y con el campo del
//! archivo vacío, porque en esta etapa no hay adjuntos.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use base64::prelude::*;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::cliente::ErrorDeLectura;
use crate::paginas::{Destinatario, Docente, MensajeEnviado, MensajeEnviadoCompleto, Respuesta};
use crate::sesion_frenada::ErrorDePedido;
use crate::subida::{self, ArchivoSubido, Subida};
use crate::vuelta::Azar;

pub mod datos;
pub mod en_la_app;

/// El largo máximo del texto, contado como `length` de JavaScript (`MAX_TEXTO`).
pub const MAX_TEXTO: usize = 5000;

/// El largo máximo del asunto, contado igual (`MAX_ASUNTO`).
pub const MAX_ASUNTO: usize = 200;

/// Cuántas confirmaciones de la ventana se recuerdan: de sobra para las que se repiten mientras un mensaje sale.
const CONFIRMACIONES: usize = 20;

/// Cuántos mensajes nuevos de la bandeja de enviados se abren, como mucho, para encontrar el que se mandó.
const ENVIADOS_A_ABRIR: usize = 3;

const CORTADA: &str = "Se cortó el envío del mensaje: buscalo en la bandeja de enviados de MIeL.";

/// Lo que la ventana pide responder: un mensaje de la bandeja de entrada, a quien lo escribió.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeRespuesta {
    pub comision_id: String,
    pub mensaje_id: String,
    pub texto: String,
    /// Mandarlo aunque uno igual haya quedado sin confirmar y no aparezca: lo pide la persona, aparte.
    #[serde(default)]
    pub mandar_igual: bool,
}

/// Lo que la ventana pide redactar: un mensaje nuevo a un docente o a todos los docentes de la comisión.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeMensaje {
    pub comision_id: String,
    pub destinatario: Destinatario,
    pub asunto: String,
    pub texto: String,
    /// Como en `PedidoDeRespuesta`.
    #[serde(default)]
    pub mandar_igual: bool,
}

/// Cómo figura en la bandeja de enviados de MIeL un mensaje que salió.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MensajeEnMiel {
    pub id: String,
    /// Fecha y hora de MIeL, como `aaaa-mm-ddThh:mm:ss`.
    pub fecha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "estado", rename_all = "camelCase")]
pub enum ResultadoDeMensaje {
    /// Salió y figura en la bandeja de enviados, con su texto.
    Enviado {
        #[serde(rename = "enMiel")]
        en_miel: MensajeEnMiel,
    },
    /// Salió hacia MIeL, pero no se sabe si llegó: no respondió, o todavía no figura. Antes de mandar otro en esa
    /// materia se lo vuelve a buscar.
    SinConfirmar { detalle: String },
    /// No salió: uno igual (a la misma persona, con el mismo texto) quedó sin confirmar y no aparece en la bandeja de
    /// enviados. Que no aparezca no prueba que no haya llegado, así que sale de nuevo solo con `mandar_igual`.
    AnteriorSinEncontrar { detalle: String },
}

/// Lo que escribir le pide a MIeL: las páginas, o unas de mentira en los tests. Todo como pedidos del usuario.
pub(crate) trait PaginasDeEscritura {
    /// Los docentes de la página Redactar.
    async fn docentes(&self, comision_id: &str) -> Result<Vec<Docente>, ErrorDeLectura>;
    /// El formulario de respuesta del mensaje abierto; `None` si no se puede responder.
    async fn formulario_de_respuesta(&self, comision_id: &str, mensaje_id: &str) -> Result<Option<Respuesta>, ErrorDeLectura>;
    async fn responder(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido>;
    async fn redactar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido>;
    /// La primera página de la bandeja de enviados.
    async fn enviados(&self, comision_id: &str) -> Result<Vec<MensajeEnviado>, ErrorDeLectura>;
    async fn enviado(&self, comision_id: &str, id: &str) -> Result<MensajeEnviadoCompleto, ErrorDeLectura>;
    /// Vuelve a entrar si la sesión venció: `true` si quedó adentro.
    async fn retomar_la_sesion(&self) -> bool;
}

/// Lo que se sabe en la app, sin pedirle nada a MIeL.
pub(crate) trait AlrededorDeLaEscritura {
    /// Si la comisión es una de las que se siguen.
    fn seguida(&self, comision_id: &str) -> Result<bool, String>;
    /// Si el mensaje está guardado en la bandeja de entrada de esa comisión.
    fn mensaje_guardado(&self, comision_id: &str, mensaje_id: &str) -> Result<bool, String>;
    /// El último mensaje que quedó sin confirmar en esa comisión. Se guarda en la base: sigue ahí aunque se cierre
    /// la app, y se borra con los datos de la cuenta.
    fn sin_confirmar(&self, comision_id: &str) -> Result<Option<SinConfirmar>, String>;
    /// Lo anota, o con `None` lo olvida.
    fn anotar_sin_confirmar(&self, comision_id: &str, pendiente: Option<&SinConfirmar>) -> Result<(), String>;
}

type Resultado<T> = Result<T, String>;

/// Un mensaje que salió y no se encontró en la bandeja de enviados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinConfirmar {
    /// A quién iba: el mismo texto a otra persona es otro mensaje.
    destino: String,
    texto: String,
    /// Los mensajes que había en la bandeja de enviados antes de mandarlo: el que salió es uno nuevo.
    antes: HashSet<String>,
}

#[derive(Default)]
struct Estado {
    /// Cada confirmación ya pedida, con su resultado cuando lo tiene: pedirla de nuevo no la vuelve a mandar.
    envios: HashMap<String, watch::Receiver<Option<Resultado<ResultadoDeMensaje>>>>,
    /// Las confirmaciones de `envios`, de la más vieja a la más nueva, para olvidar las viejas.
    orden: VecDeque<String>,
}

pub struct Escritura<P, A> {
    paginas: P,
    alrededor: A,
    estado: Mutex<Estado>,
    /// Hay un mensaje saliendo o comprobándose.
    saliendo: watch::Sender<bool>,
}

impl<P: PaginasDeEscritura, A: AlrededorDeLaEscritura> Escritura<P, A> {
    pub fn new(paginas: P, alrededor: A) -> Escritura<P, A> {
        Escritura { paginas, alrededor, estado: Mutex::default(), saliendo: watch::Sender::new(false) }
    }

    /// ¿Está saliendo un mensaje? Mientras tanto no se instala una actualización.
    pub fn en_curso(&self) -> bool {
        *self.saliendo.borrow()
    }

    /// Espera a que termine el mensaje que está saliendo, si hay uno: al salir de la app, para saber si llegó.
    pub async fn al_cerrar(&self) {
        let _ = self.saliendo.subscribe().wait_for(|saliendo| !saliendo).await;
    }

    /// Los docentes a los que se les puede escribir en una comisión que se sigue, leídos de MIeL en el momento.
    pub async fn docentes(&self, comision_id: &str) -> Resultado<Vec<Docente>> {
        self.revisar_la_comision(comision_id)?;
        let leidos = match self.paginas.docentes(comision_id).await {
            Err(err) if err.puede_ser_la_sesion_vencida() && self.paginas.retomar_la_sesion().await => self.paginas.docentes(comision_id).await,
            otro => otro,
        };
        leidos.map_err(|err| err.mensaje())
    }

    /// Responde un mensaje a quien lo escribió, que tiene que ser un docente. Una confirmación (`token`) sale una
    /// sola vez, y mientras sale un mensaje no sale otro.
    pub async fn responder(&self, pedido: PedidoDeRespuesta, token: String) -> Resultado<ResultadoDeMensaje> {
        self.una_vez(token, async || self.correr_la_respuesta(pedido).await).await
    }

    /// Manda un mensaje nuevo a un docente o a todos, como `responder`.
    pub async fn redactar(&self, pedido: PedidoDeMensaje, token: String) -> Resultado<ResultadoDeMensaje> {
        self.una_vez(token, async || self.correr_el_mensaje_nuevo(pedido).await).await
    }

    async fn una_vez(&self, token: String, correr: impl AsyncFnOnce() -> Resultado<ResultadoDeMensaje>) -> Resultado<ResultadoDeMensaje> {
        let avisar = {
            let mut estado = self.estado.lock().unwrap();
            match estado.envios.get(&token) {
                Some(repetido) => Err(repetido.clone()),
                // Se marca bajo el mismo candado que las confirmaciones: dos no pueden empezar a la vez.
                None if !self.saliendo.send_if_modified(|saliendo| !std::mem::replace(saliendo, true)) => {
                    return Err("Ya está saliendo un mensaje: esperá a que termine.".into());
                }
                None => {
                    let (avisar, resultado) = watch::channel(None);
                    estado.envios.insert(token.clone(), resultado);
                    estado.orden.push_back(token);
                    while estado.orden.len() > CONFIRMACIONES {
                        let vieja = estado.orden.pop_front().unwrap();
                        estado.envios.remove(&vieja);
                    }
                    Ok(avisar)
                }
            }
        };
        let avisar = match avisar {
            Ok(avisar) => avisar,
            // Si el envío se cortó, no se sabe si salió: no es un rechazo, que dice que no salió nada.
            Err(mut repetido) => {
                let cortada = || Ok(ResultadoDeMensaje::SinConfirmar { detalle: CORTADA.into() });
                return match repetido.wait_for(Option::is_some).await {
                    Ok(resultado) => resultado.clone().unwrap_or_else(cortada),
                    Err(_) => cortada(),
                };
            }
        };
        let resultado = {
            let _saliendo = Saliendo(&self.saliendo);
            correr().await
        };
        let _ = avisar.send(Some(resultado.clone()));
        resultado
    }

    /// Antes de mandar vuelve a abrir el mensaje en MIeL: así la sesión se recupera antes, y no después, y se sabe a
    /// quién va.
    async fn correr_la_respuesta(&self, pedido: PedidoDeRespuesta) -> Resultado<ResultadoDeMensaje> {
        let PedidoDeRespuesta { comision_id, mensaje_id, texto, mandar_igual } = &pedido;
        self.revisar_la_comision(comision_id)?;
        if !self.alrededor.mensaje_guardado(comision_id, mensaje_id)? {
            return Err("Ese mensaje no está en la bandeja de entrada de la materia".into());
        }
        let leido = match self.paginas.formulario_de_respuesta(comision_id, mensaje_id).await {
            Err(err) if err.puede_ser_la_sesion_vencida() && self.paginas.retomar_la_sesion().await => {
                self.paginas.formulario_de_respuesta(comision_id, mensaje_id).await
            }
            otro => otro,
        };
        let Some(formulario) = leido.map_err(|err| err.mensaje())? else {
            return Err("MIeL no deja responder ese mensaje".into());
        };
        if formulario.responde_a != *mensaje_id {
            return Err("MIeL mostró otro mensaje".into());
        }
        if formulario.destinatario.tipo != "tutor" {
            return Err("Solo se les puede responder a los docentes".into());
        }
        let subida = respuesta(&formulario, texto, &mut crate::vuelta::azar());
        self.mandar(comision_id, &format!("respuesta a {mensaje_id}"), texto, *mandar_igual, Envio::Respuesta(subida)).await
    }

    /// El destinatario tiene que figurar en Redactar en ese momento: se revisa contra MIeL, nunca contra lo que dice
    /// la ventana, y esa lectura también recupera la sesión antes de mandar.
    async fn correr_el_mensaje_nuevo(&self, pedido: PedidoDeMensaje) -> Resultado<ResultadoDeMensaje> {
        let PedidoDeMensaje { comision_id, destinatario, asunto, texto, mandar_igual } = &pedido;
        let docentes = self.docentes(comision_id).await?;
        if !docentes.iter().any(|d| d.tipo == destinatario.tipo && d.id == destinatario.id) {
            return Err("El destinatario no es docente de la materia".into());
        }
        let subida = mensaje_nuevo(destinatario, asunto, texto, &mut crate::vuelta::azar());
        let destino = format!("{} {}: {}", destinatario.tipo, destinatario.id, asunto.trim());
        self.mandar(comision_id, &destino, texto, *mandar_igual, Envio::Nuevo(subida)).await
    }

    /// Manda el mensaje una sola vez y lo busca en la bandeja de enviados. Si el anterior de esa materia quedó sin
    /// confirmar, primero lo busca a él: si está y era el mismo mensaje (a la misma persona, con el mismo texto), no
    /// lo vuelve a mandar; si es el mismo y no está, tampoco, salvo con `mandar_igual`. `destino` dice a quién va, y
    /// en un mensaje nuevo también con qué asunto.
    async fn mandar(&self, comision_id: &str, destino: &str, texto: &str, mandar_igual: bool, envio: Envio) -> Resultado<ResultadoDeMensaje> {
        if let Some(previo) = self.alrededor.sin_confirmar(comision_id)? {
            let encontrado = self
                .buscar(comision_id, &previo.antes, &previo.texto)
                .await
                .map_err(|err| format!("Antes de volver a mandar hay que revisar la bandeja de enviados, y no se pudo: {err}"))?;
            let mismo = previo.destino == destino && mismo_texto(&previo.texto, texto);
            match encontrado {
                Some(en_miel) if mismo => {
                    self.olvidar_el_sin_confirmar(comision_id);
                    return Ok(ResultadoDeMensaje::Enviado { en_miel });
                }
                // Que no aparezca no prueba que no haya llegado: MIeL puede mostrarlo con el texto un poco distinto,
                // tardar en listarlo o tenerlo detrás de otros mensajes nuevos.
                None if mismo && !mandar_igual => {
                    let detalle = "Un mensaje igual quedó sin confirmar y no aparece en la bandeja de enviados de MIeL".into();
                    return Ok(ResultadoDeMensaje::AnteriorSinEncontrar { detalle });
                }
                // Otro mensaje: el nuevo toma su lugar.
                _ => {}
            }
        }

        // Lo que ya había en enviados, para reconocer después el mensaje nuevo. Si no se puede leer, no sale.
        let antes: HashSet<String> = self.paginas.enviados(comision_id).await.map_err(|err| err.mensaje())?.into_iter().map(|m| m.id).collect();
        // Se anota antes de mandarlo, como una entrega: si la app se corta en el medio, el próximo intento lo busca.
        // Si no se puede anotar, no sale.
        let pendiente = SinConfirmar { destino: destino.to_string(), texto: texto.to_string(), antes };
        self.alrededor.anotar_sin_confirmar(comision_id, Some(&pendiente))?;
        let enviado = match envio {
            Envio::Respuesta(subida) => self.paginas.responder(comision_id, subida).await,
            Envio::Nuevo(subida) => self.paginas.redactar(comision_id, subida).await,
        };
        let fallo = match enviado {
            Ok(()) => None,
            // El freno no lo dejó salir: no salió nada.
            Err(ErrorDePedido::Frenado(motivo)) => {
                self.olvidar_el_sin_confirmar(comision_id);
                return Err(motivo);
            }
            // Cualquier otro error puede llegar con el mensaje ya mandado: por ejemplo, "no se pudo conectar" en la
            // redirección que sigue al envío. Se lo busca.
            Err(err) => Some(err.mensaje()),
        };

        // La respuesta de MIeL no prueba nada: se busca el mensaje. Aunque la respuesta haya fallado, puede que figure.
        let detalle = match self.buscar(comision_id, &pendiente.antes, texto).await {
            Ok(Some(en_miel)) => {
                self.olvidar_el_sin_confirmar(comision_id);
                return Ok(ResultadoDeMensaje::Enviado { en_miel });
            }
            Ok(None) => fallo.unwrap_or_else(|| "MIeL recibió el mensaje, pero todavía no figura en la bandeja de enviados".into()),
            Err(err) => fallo.unwrap_or_else(|| format!("MIeL recibió el mensaje, pero no se pudo revisar la bandeja de enviados: {err}")),
        };
        Ok(ResultadoDeMensaje::SinConfirmar { detalle })
    }

    /// Ya se sabe qué pasó con el mensaje anotado. Si no se puede borrar, queda: a lo sumo, el próximo igual se busca
    /// de más.
    fn olvidar_el_sin_confirmar(&self, comision_id: &str) {
        if let Err(err) = self.alrededor.anotar_sin_confirmar(comision_id, None) {
            eprintln!("No se pudo olvidar un mensaje sin confirmar: {err}");
        }
    }

    /// Busca entre los mensajes de la bandeja de enviados que no estaban `antes` uno con el mismo texto.
    async fn buscar(&self, comision_id: &str, antes: &HashSet<String>, texto: &str) -> Resultado<Option<MensajeEnMiel>> {
        let enviados = self.paginas.enviados(comision_id).await.map_err(|err| err.mensaje())?;
        for nuevo in enviados.iter().filter(|m| !antes.contains(&m.id)).take(ENVIADOS_A_ABRIR) {
            let abierto = self.paginas.enviado(comision_id, &nuevo.id).await.map_err(|err| err.mensaje())?;
            if mismo_texto(&abierto.texto, texto) {
                return Ok(Some(MensajeEnMiel { id: abierto.id, fecha: abierto.fecha }));
            }
        }
        Ok(None)
    }

    fn revisar_la_comision(&self, comision_id: &str) -> Resultado<()> {
        match self.alrededor.seguida(comision_id)? {
            true => Ok(()),
            false => Err("Solo se les puede escribir a los docentes de una materia que se sigue".into()),
        }
    }
}

enum Envio {
    Respuesta(Subida),
    Nuevo(Subida),
}

/// Mientras vive, hay un mensaje saliendo; al terminar (o si se corta el envío) se libera.
struct Saliendo<'a>(&'a watch::Sender<bool>);

impl Drop for Saliendo<'_> {
    fn drop(&mut self) {
        self.0.send_replace(false);
    }
}

/// ¿Es el texto que se mandó? MIeL lo devuelve con un renglón por párrafo y los vacíos a su manera: se comparan
/// las palabras, sin mirar los espacios (tampoco los `&nbsp;` de los párrafos vacíos).
fn mismo_texto(en_miel: &str, mandado: &str) -> bool {
    let palabras = |texto: &str| texto.split_whitespace().collect::<Vec<_>>().join(" ");
    palabras(en_miel) == palabras(mandado)
}

/// El formulario "Responder" de un mensaje abierto, solo a quien lo escribió.
pub fn respuesta(respuesta: &Respuesta, texto: &str, azar: &mut Azar) -> Subida {
    let Destinatario { tipo, id } = &respuesta.destinatario;
    let campos = [
        ("respondeA", respuesta.responde_a.as_str()),
        ("responderATodos", "0"),
        ("destinatarios", ""),
        (&format!("{tipo}[]"), id.as_str()),
        ("texto", &texto_para_miel(texto)),
    ];
    subida::armar(campos.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), sin_archivo(), azar)
}

/// El formulario de Redactar, a un docente o a todos. En la página, `adjuntoReenvio` va después del archivo;
/// acá va antes, porque la subida deja el archivo al final, y MIeL lee los campos por su nombre.
pub fn mensaje_nuevo(destinatario: &Destinatario, asunto: &str, texto: &str, azar: &mut Azar) -> Subida {
    let campos = [
        ("borrador", "0"),
        ("destinatarios", ""),
        (&format!("{}[]", destinatario.tipo), destinatario.id.as_str()),
        ("asunto", asunto.trim()),
        ("texto", &texto_para_miel(texto)),
        ("adjuntoReenvio", ""),
    ];
    subida::armar(campos.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), sin_archivo(), azar)
}

/// Sin archivo elegido, Chrome manda igual el campo, con el nombre vacío y sin bytes.
fn sin_archivo() -> ArchivoSubido {
    ArchivoSubido { campo: "archivo".into(), nombre: String::new(), datos: vec![] }
}

/// MIeL espera el texto del editor de la página (TinyMCE) en HTML y pasado a base64.
fn texto_para_miel(texto: &str) -> String {
    BASE64_STANDARD.encode(texto_en_html(texto))
}

/// Un párrafo por renglón, como lo arma el editor al apretar Enter, y un renglón vacío como párrafo vacío.
/// Las tildes y cualquier otro carácter fuera de ASCII van como `&#número;`, como el editor las pasa a
/// entidades: así el base64 no depende de cómo decodifica MIeL los bytes.
pub fn texto_en_html(texto: &str) -> String {
    texto
        .trim()
        .lines()
        .map(|renglon| match renglon.trim_end() {
            "" => "<p>&nbsp;</p>".to_string(),
            renglon => format!("<p>{}</p>", escapar(renglon)),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn escapar(renglon: &str) -> String {
    let mut html = String::with_capacity(renglon.len());
    for c in renglon.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            c if c.is_ascii() => html.push(c),
            c => html.push_str(&format!("&#{};", u32::from(c))),
        }
    }
    html
}

#[cfg(test)]
mod tests_del_servicio;

#[cfg(test)]
mod tests {
    use super::*;

    fn fijo() -> Azar {
        Box::new(|| 0.0)
    }

    fn campos(subida: &Subida) -> Vec<(&str, &str)> {
        subida.campos.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect()
    }

    fn html(base64: &str) -> String {
        String::from_utf8(BASE64_STANDARD.decode(base64).unwrap()).unwrap()
    }

    #[test]
    fn la_respuesta_va_solo_a_quien_escribio_con_el_numero_del_mensaje() {
        let a_responder = Respuesta {
            responde_a: "70002".into(),
            destinatario: Destinatario { tipo: "tutor".into(), id: "501".into() },
        };

        let subida = respuesta(&a_responder, "Gracias, Ana.", &mut fijo());

        let campos = campos(&subida);
        assert_eq!(
            campos[..4],
            [("respondeA", "70002"), ("responderATodos", "0"), ("destinatarios", ""), ("tutor[]", "501")]
        );
        assert_eq!(campos[4].0, "texto");
        assert_eq!(html(campos[4].1), "<p>Gracias, Ana.</p>");
        assert_eq!(campos.len(), 5);
    }

    #[test]
    fn el_mensaje_nuevo_lleva_el_destinatario_el_asunto_y_no_es_borrador() {
        let todos = Destinatario { tipo: "tutores".into(), id: "0".into() };

        let subida = mensaje_nuevo(&todos, "  Consulta  ", "Hola.", &mut fijo());

        let campos = campos(&subida);
        assert_eq!(campos[..4], [("borrador", "0"), ("destinatarios", ""), ("tutores[]", "0"), ("asunto", "Consulta")]);
        assert_eq!((campos[4].0, html(campos[4].1).as_str()), ("texto", "<p>Hola.</p>"));
        assert_eq!(campos[5], ("adjuntoReenvio", ""));
    }

    #[test]
    fn sale_con_el_campo_del_archivo_vacio_como_lo_manda_chrome_sin_archivo() {
        let todos = Destinatario { tipo: "tutores".into(), id: "0".into() };
        let cuerpo = String::from_utf8(subida::cuerpo(&mensaje_nuevo(&todos, "A", "B", &mut fijo()))).unwrap();

        let vacio = "Content-Disposition: form-data; name=\"archivo\"; filename=\"\"\r\nContent-Type: application/octet-stream\r\n\r\n\r\n";
        assert!(cuerpo.contains(vacio), "{cuerpo}");
    }

    #[test]
    fn cada_renglon_es_un_parrafo_y_los_vacios_quedan_como_parrafos_vacios() {
        assert_eq!(texto_en_html("\n Hola, Ana.\r\n\r\n¿Se puede?  \nGracias.\n\n"), "<p>Hola, Ana.</p>\n<p>&nbsp;</p>\n<p>&#191;Se puede?</p>\n<p>Gracias.</p>");
    }

    #[test]
    fn el_html_y_lo_que_no_es_ascii_van_escapados() {
        assert_eq!(texto_en_html("a < b && c > d"), "<p>a &lt; b &amp;&amp; c &gt; d</p>");
        assert_eq!(texto_en_html("Peña, ñandú 😀"), "<p>Pe&#241;a, &#241;and&#250; &#128512;</p>");
    }
}
