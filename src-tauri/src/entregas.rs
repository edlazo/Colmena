//! Lo que pide entregar una práctica, como `EntregasService` (`src/core/entregas/entregas-service.ts`). Se hace
//! en el momento, fuera de las vueltas de sincronización. Por ahora solo en el modo pruebas.
//!
//! A diferencia de Electron, el archivo no llega como ruta sino entero desde la ventana: en Tauri la ventana no
//! ve rutas. Lo que sube es lo que llegó.

use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Local, TimeDelta};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use unicode_normalization::UnicodeNormalization;

use crate::avisos::EntregaHecha;
use crate::ciclo::RelojLocal;
use crate::cliente::ErrorDeLectura;
use crate::paginas::{FormularioDeEntrega, PaginaDeEntrega, PasoHistorial, Practica};
use crate::panel::{iso, sello_local};
use crate::sesion_frenada::ErrorDePedido;
use crate::subida::{self, ArchivoSubido, Subida};

pub mod datos;
pub mod en_la_app;
pub mod pendientes;
pub mod simulacion;

/// Lo más que acepta MIeL por entrega (`MAX_BYTES`).
pub const MAX_BYTES: usize = 40 * 1024 * 1024;

/// El largo máximo del mensaje para el docente, contado como `length` de JavaScript (`MAX_MENSAJE`).
pub const MAX_MENSAJE: usize = 2000;

/// La cuenta para deshacer dura 10 segundos: si la ventana no avisa que terminó, a los 30 se da por terminada.
const DURA_LA_CUENTA: TimeDelta = TimeDelta::seconds(30);

/// Lo que la ventana pide entregar. El archivo va aparte.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeEntrega {
    pub comision_id: String,
    pub practica_id: String,
    /// El `id` de uno de los docentes del formulario.
    pub docente: String,
    /// El `id` del grupo, solo en las grupales.
    pub grupo: Option<String>,
    pub mensaje: String,
}

/// El archivo elegido en la ventana, entero.
pub struct ArchivoElegido {
    pub nombre: String,
    pub datos: Vec<u8>,
}

/// Lo que salió (o hubiera salido, en simulación) hacia MIeL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComprobanteDeEntrega {
    /// Cuándo, como `aaaa-mm-ddThh:mm` en hora local.
    pub fecha: String,
    pub archivo: String,
    pub bytes: usize,
    /// En modo simulación no se manda nada a MIeL.
    pub simulada: bool,
}

/// Cada confirmación de la ventana: su número, para que la misma entrega no salga dos veces, y si se confirmó
/// viendo el modo simulación.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EnvioDeEntrega {
    pub token: String,
    pub simulada: bool,
}

/// Cómo figura la entrega en el historial de la práctica en MIeL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntregaEnMiel {
    /// Fecha y hora de MIeL, como `aaaa-mm-ddThh:mm:ss`.
    pub fecha: String,
    /// 2 para "2º ENTREGA"; `None` si MIeL no la numera.
    pub numero: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "estado", rename_all = "camelCase")]
pub enum ResultadoDeEntrega {
    /// Modo simulación: no salió nada.
    Simulada { comprobante: ComprobanteDeEntrega },
    /// Salió y, al volver a leer la práctica, ya figura en MIeL.
    Registrada {
        comprobante: ComprobanteDeEntrega,
        #[serde(rename = "enMiel")]
        en_miel: EntregaEnMiel,
    },
    /// Salió hacia MIeL, pero no se sabe si llegó: no respondió, o todavía no figura. No se vuelve a mandar.
    SinConfirmar { comprobante: ComprobanteDeEntrega, detalle: String },
}

/// Una entrega que salió (o está saliendo) hacia MIeL y todavía no se confirmó.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntregaSinConfirmar {
    pub comision_id: String,
    pub practica_id: String,
    pub archivo: String,
    /// Cuántas entregas mostraba la práctica antes de enviar: la nueva es una de las de más.
    pub entregas_antes: usize,
    /// Cuándo salió (ISO).
    pub enviada_el: String,
}

/// Lo que se le mandaría a MIeL: los campos del formulario, en su orden, y el archivo, ya revisados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvioPreparado {
    pub campos: Vec<(String, String)>,
    pub nombre: String,
    pub bytes: usize,
}

/// Lo que las entregas le piden a MIeL: las páginas, o unas de mentira en los tests.
pub(crate) trait PaginasDeEntrega {
    /// La página de la práctica: su formulario de entrega y cuántas entregas muestra su historial.
    async fn pagina_de_entrega(&self, comision_id: &str, practica_id: &str) -> Result<PaginaDeEntrega, ErrorDeLectura>;
    async fn entregar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido>;
    /// Como pedidos del usuario: no cuentan para los límites de la vuelta en curso.
    async fn practica(&self, comision_id: &str, practica_id: &str) -> Result<Vec<PasoHistorial>, ErrorDeLectura>;
    async fn practicas(&self, comision_id: &str) -> Result<Vec<Practica>, ErrorDeLectura>;
    /// Vuelve a entrar si la sesión venció: `true` si quedó adentro.
    async fn retomar_la_sesion(&self) -> bool;
}

/// Lo que rodea a una entrega en la app: el modo simulación, dónde se anota hasta confirmarla, dónde queda lo que
/// se vuelve a leer de MIeL y el aviso "Entrega registrada".
pub(crate) trait AlrededorDeLaEntrega {
    /// Si está prendido el modo simulación.
    fn simulacion(&self) -> bool;
    /// Anota la entrega antes de salir; se borra al confirmarla. Si no se confirma, o la app se cierra antes, se
    /// sigue buscando después de cada vuelta.
    fn anotar(&self, entrega: &EntregaSinConfirmar) -> Result<(), String>;
    /// Al confirmarla, o si al final no salió.
    fn olvidar(&self, entrega: &EntregaSinConfirmar);
    /// Guarda la lista de prácticas y el historial, como una vuelta: la lista primero, así el historial se guarda
    /// sobre una práctica que ya existe.
    fn guardar(&self, comision_id: &str, practica_id: &str, practicas: &[Practica], historial: &[PasoHistorial]) -> Result<(), String>;
    /// Después de guardarla: recordatorios, pantallas y el aviso "Entrega registrada".
    fn registrada(&self, entrega: &EntregaHecha);
}

type Resultado<T> = Result<T, String>;

#[derive(Default)]
struct Estado {
    /// El último formulario leído de cada práctica (`comisión/práctica`): contra él se revisa lo que pide la ventana.
    formularios: HashMap<String, FormularioDeEntrega>,
    /// Cuántas entregas mostraba cada práctica al leer su formulario: una más después de enviar es la nueva.
    entregas_antes: HashMap<String, usize>,
    /// Cada confirmación ya pedida, con su resultado cuando lo tiene: pedirla de nuevo no la vuelve a mandar.
    envios: HashMap<String, watch::Receiver<Option<Resultado<ResultadoDeEntrega>>>>,
    /// Hay una entrega saliendo.
    saliendo: bool,
    /// La app se está cerrando: ya no sale ninguna subida.
    cerrando: bool,
    /// Hasta cuándo dura la cuenta para deshacer que avisó la ventana.
    cuenta_hasta: Option<DateTime<Local>>,
}

pub struct Entregas<P, A> {
    paginas: P,
    alrededor: A,
    reloj: RelojLocal,
    estado: Mutex<Estado>,
    /// El archivo subiendo a MIeL: es lo único que no se puede cortar.
    subiendo: watch::Sender<bool>,
}

impl<P: PaginasDeEntrega, A: AlrededorDeLaEntrega> Entregas<P, A> {
    pub fn new(paginas: P, alrededor: A, reloj: RelojLocal) -> Entregas<P, A> {
        Entregas { paginas, alrededor, reloj, estado: Mutex::default(), subiendo: watch::Sender::new(false) }
    }

    /// El formulario de entrega, o `None` si MIeL no lo muestra. Si la sesión venció, vuelve a entrar una sola vez.
    pub async fn formulario(&self, comision_id: &str, practica_id: &str) -> Resultado<Option<FormularioDeEntrega>> {
        let leida = match self.paginas.pagina_de_entrega(comision_id, practica_id).await {
            Err(err) if err.puede_ser_la_sesion_vencida() && self.paginas.retomar_la_sesion().await => {
                self.paginas.pagina_de_entrega(comision_id, practica_id).await
            }
            otro => otro,
        }
        .map_err(|err| err.mensaje())?;
        let clave = clave(comision_id, practica_id);
        let mut estado = self.estado.lock().unwrap();
        match &leida.form {
            Some(form) => estado.formularios.insert(clave.clone(), form.clone()),
            None => estado.formularios.remove(&clave),
        };
        estado.entregas_antes.insert(clave, leida.entregas);
        Ok(leida.form)
    }

    /// Revisa todo lo que se mandaría: el docente y el grupo contra el formulario leído de MIeL, el mensaje y el
    /// archivo. El número de la práctica sale del formulario, no de la ventana.
    pub fn preparar(&self, pedido: &PedidoDeEntrega, archivo: &ArchivoElegido) -> Resultado<EnvioPreparado> {
        let estado = self.estado.lock().unwrap();
        let Some(form) = estado.formularios.get(&clave(&pedido.comision_id, &pedido.practica_id)) else {
            return Err("Primero hay que leer el formulario de entrega de esta práctica.".into());
        };
        if !form.docentes.iter().any(|d| d.id == pedido.docente) {
            return Err("El docente elegido no está en el formulario de MIeL.".into());
        }
        // "Otro grupo" (el 0) pide en MIeL datos que acá no están.
        let grupo_valido = pedido.grupo.as_ref().is_some_and(|g| g != "0" && form.grupos.iter().any(|o| &o.id == g));
        let grupo_equivocado = if form.grupal { !grupo_valido } else { pedido.grupo.is_some() };
        if grupo_equivocado {
            return Err("El grupo elegido no está en el formulario de MIeL.".into());
        }
        if pedido.mensaje.encode_utf16().count() > MAX_MENSAJE {
            return Err(format!("El mensaje pasa los {MAX_MENSAJE} caracteres."));
        }
        if archivo.datos.is_empty() {
            return Err("El archivo está vacío.".into());
        }
        if archivo.datos.len() > MAX_BYTES {
            return Err("El archivo pasa los 40 MB que acepta MIeL.".into());
        }

        let mut campos = vec![
            ("codPractica".to_string(), form.cod_practica.clone()),
            ("tutorDestinatario".to_string(), pedido.docente.clone()),
            ("observaciones".to_string(), pedido.mensaje.clone()),
        ];
        if let (true, Some(grupo)) = (form.grupal, &pedido.grupo) {
            // Una casilla marcada sin `value` se manda como "on".
            campos.push(("grupal".into(), "on".into()));
            campos.push(("grupo".into(), grupo.clone()));
        }
        Ok(EnvioPreparado { campos, nombre: archivo.nombre.clone(), bytes: archivo.datos.len() })
    }

    /// Modo simulación: hace todos los pasos menos el envío. No se le pide nada a MIeL.
    pub fn simular(&self, pedido: &PedidoDeEntrega, archivo: &ArchivoElegido) -> Resultado<ComprobanteDeEntrega> {
        let envio = self.preparar(pedido, archivo)?;
        Ok(ComprobanteDeEntrega { fecha: sello_local((self.reloj)().fixed_offset()), archivo: envio.nombre, bytes: envio.bytes, simulada: true })
    }

    /// ¿Hay una entrega saliendo hacia MIeL?
    pub fn ocupada(&self) -> bool {
        self.estado.lock().unwrap().saliendo
    }

    /// La cuenta para deshacer vive en la ventana: avisa cuándo empieza y cuándo termina. Si la ventana se cae sin
    /// avisar, deja de contar sola al rato, para no trabar nada para siempre.
    pub fn cuenta(&self, prendida: bool) {
        self.estado.lock().unwrap().cuenta_hasta = prendida.then(|| (self.reloj)() + DURA_LA_CUENTA);
    }

    /// ¿Hay una entrega en curso, en la cuenta para deshacer o saliendo? Mientras tanto no se instala una actualización.
    #[allow(dead_code)] // Lo usan las actualizaciones, que todavía no están en Rust.
    pub fn en_curso(&self) -> bool {
        let cuenta_hasta = self.estado.lock().unwrap().cuenta_hasta;
        self.ocupada() || cuenta_hasta.is_some_and(|hasta| (self.reloj)() < hasta)
    }

    /// Al salir de la app: termina cuando no queda ningún archivo subiendo, porque cortarlo lo deja a medias. La
    /// comprobación posterior no se espera, y desde acá no sale ninguna subida más.
    pub async fn al_cerrar(&self) {
        self.estado.lock().unwrap().cerrando = true;
        let _ = self.subiendo.subscribe().wait_for(|subiendo| !subiendo).await;
    }

    /// Envía la entrega, o la simula si el modo simulación está prendido. Una confirmación sale una sola vez:
    /// pedirla de nuevo devuelve el mismo resultado. Mientras sale una, no sale otra. Si falla antes de salir, es un
    /// error y no se mandó nada; si falla después, no se reintenta.
    pub async fn enviar(&self, pedido: PedidoDeEntrega, archivo: ArchivoElegido, envio: EnvioDeEntrega) -> Resultado<ResultadoDeEntrega> {
        let avisar = {
            let mut estado = self.estado.lock().unwrap();
            match estado.envios.get(&envio.token) {
                Some(repetido) => Err(repetido.clone()),
                None if estado.saliendo => return Err("Ya hay una entrega saliendo: esperá a que termine.".into()),
                None => {
                    let (avisar, resultado) = watch::channel(None);
                    estado.envios.insert(envio.token.clone(), resultado);
                    estado.saliendo = true;
                    Ok(avisar)
                }
            }
        };
        let avisar = match avisar {
            Ok(avisar) => avisar,
            Err(mut repetido) => {
                return match repetido.wait_for(Option::is_some).await {
                    Ok(resultado) => resultado.clone().unwrap_or_else(|| Err(CORTADA.into())),
                    Err(_) => Err(CORTADA.into()),
                };
            }
        };
        let resultado = {
            let _saliendo = Saliendo(&self.estado);
            self.correr(pedido, archivo, envio).await
        };
        let _ = avisar.send(Some(resultado.clone()));
        resultado
    }

    async fn correr(&self, pedido: PedidoDeEntrega, archivo: ArchivoElegido, envio: EnvioDeEntrega) -> Resultado<ResultadoDeEntrega> {
        // Lo que se confirmó es lo que pasa: si el modo cambió en el medio, se vuelve a confirmar.
        if envio.simulada != self.alrededor.simulacion() {
            return Err("El modo simulación cambió mientras confirmabas. Volvé a confirmar la entrega.".into());
        }
        if envio.simulada {
            return Ok(ResultadoDeEntrega::Simulada { comprobante: self.simular(&pedido, &archivo)? });
        }

        let (comision_id, practica_id) = (pedido.comision_id.as_str(), pedido.practica_id.as_str());
        if !self.estado.lock().unwrap().formularios.contains_key(&clave(comision_id, practica_id)) {
            return Err("Primero hay que leer el formulario de entrega de esta práctica.".into());
        }
        // Como en el navegador, la entrega sale desde la página de la práctica recién abierta: así se revisa contra
        // lo último de MIeL y, si la sesión venció, se vuelve a entrar antes de mandar.
        if self.formulario(comision_id, practica_id).await?.is_none() {
            return Err("MIeL ya no muestra el formulario de entrega de esta práctica.".into());
        }
        let EnvioPreparado { campos, nombre, bytes } = self.preparar(&pedido, &archivo)?;

        let enviada = (self.reloj)();
        let comprobante = ComprobanteDeEntrega { fecha: sello_local(enviada.fixed_offset()), archivo: nombre.clone(), bytes, simulada: false };
        let antes = self.estado.lock().unwrap().entregas_antes.get(&clave(comision_id, practica_id)).copied().unwrap_or(0);
        // Se anota antes de salir: si la app se cierra o se cae antes de comprobarla, se sigue buscando igual. Si no
        // se puede anotar, no sale.
        let pendiente = EntregaSinConfirmar {
            comision_id: comision_id.into(),
            practica_id: practica_id.into(),
            archivo: nombre.clone(),
            entregas_antes: antes,
            enviada_el: iso(enviada.fixed_offset()),
        };
        self.alrededor.anotar(&pendiente)?;
        {
            let estado = self.estado.lock().unwrap();
            if estado.cerrando {
                drop(estado);
                self.alrededor.olvidar(&pendiente);
                return Err("Colmena se está cerrando: no se envió nada.".into());
            }
            self.subiendo.send_replace(true);
        }
        let archivo = ArchivoSubido { campo: "archivo".into(), nombre: nombre.clone(), datos: archivo.datos };
        let subida = subida::armar(campos, archivo, &mut crate::vuelta::azar());
        let enviado = self.paginas.entregar(comision_id, subida).await;
        self.subiendo.send_replace(false);
        let fallo = match enviado {
            Ok(()) => None,
            // El freno no la dejó salir: no se mandó nada. Una vez en camino, ya no la corta.
            Err(ErrorDePedido::Frenado(motivo)) => {
                self.alrededor.olvidar(&pendiente);
                return Err(motivo);
            }
            Err(err) => Some(err.mensaje()),
        };

        // La respuesta de MIeL no prueba nada: se vuelve a leer la práctica. Aunque la respuesta haya fallado, si
        // MIeL ya contesta puede que la entrega figure igual.
        let detalle = match self.comprobar(comision_id, practica_id, antes, &nombre).await {
            Ok(Some(en_miel)) => {
                self.alrededor.olvidar(&pendiente);
                return Ok(ResultadoDeEntrega::Registrada { comprobante, en_miel });
            }
            Ok(None) => fallo.unwrap_or_else(|| "MIeL recibió el archivo, pero la entrega todavía no figura en la práctica".into()),
            Err(err) => fallo.unwrap_or_else(|| format!("MIeL recibió el archivo, pero no se pudo comprobar que figure: {err}")),
        };
        // Queda anotada: se sigue buscando después de cada vuelta.
        Ok(ResultadoDeEntrega::SinConfirmar { comprobante, detalle })
    }

    /// Comprueba en MIeL que la práctica muestre una entrega más que antes de enviar, con el mismo archivo. Si está,
    /// guarda la lista de prácticas y el historial, como una vuelta, y avisa. `None` si todavía no figura.
    async fn comprobar(&self, comision_id: &str, practica_id: &str, antes: usize, archivo: &str) -> Resultado<Option<EntregaEnMiel>> {
        let historial = match self.paginas.practica(comision_id, practica_id).await {
            Err(err) if err.puede_ser_la_sesion_vencida() && self.paginas.retomar_la_sesion().await => {
                self.paginas.practica(comision_id, practica_id).await
            }
            otro => otro,
        }
        .map_err(|err| err.mensaje())?;
        // El historial va de la más nueva a la más vieja.
        let entregas: Vec<_> = historial
            .iter()
            .filter_map(|paso| match paso {
                PasoHistorial::Entrega { numero, fecha, archivo, .. } => Some((*numero, fecha, archivo)),
                PasoHistorial::Correccion { .. } => None,
            })
            .collect();
        let Some((numero, fecha, en_miel)) = entregas.first().filter(|_| entregas.len() > antes) else {
            return Ok(None);
        };
        // En una grupal, la de más puede ser de un compañero: tiene que ser el mismo archivo.
        if let Some(en_miel) = en_miel.as_deref().filter(|en_miel| !mismo_archivo(en_miel, archivo)) {
            return Err(format!("la entrega nueva que figura es de otro archivo ({en_miel})"));
        }

        let en_miel = EntregaEnMiel { fecha: fecha.to_string(), numero: *numero };
        let practicas = match self.paginas.practicas(comision_id).await {
            Err(err) if err.puede_ser_la_sesion_vencida() && self.paginas.retomar_la_sesion().await => self.paginas.practicas(comision_id).await,
            otro => otro,
        };
        // La entrega ya figura en MIeL. Lo que no se pudo guardar o avisar lo pone al día la próxima vuelta.
        if let Ok(practicas) = practicas {
            if self.alrededor.guardar(comision_id, practica_id, &practicas, &historial).is_ok() {
                let hecha = EntregaHecha { comision_id: comision_id.into(), practica_id: practica_id.into(), fecha: en_miel.fecha.clone(), numero: en_miel.numero };
                self.alrededor.registrada(&hecha);
            }
        }
        Ok(Some(en_miel))
    }
}

/// Una entrega repetida cuya primera confirmación se cortó sin terminar.
const CORTADA: &str = "La entrega se cortó antes de terminar.";

/// Mientras vive, hay una entrega saliendo.
struct Saliendo<'a>(&'a Mutex<Estado>);

impl Drop for Saliendo<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().saliendo = false;
    }
}

fn clave(comision_id: &str, practica_id: &str) -> String {
    format!("{comision_id}/{practica_id}")
}

/// ¿Es el mismo archivo? Sin contar espacios, signos, tildes ni mayúsculas, por si MIeL lo guarda con otro nombre
/// (`sameFile`). shortcut: todavía no se vio cómo nombra MIeL un archivo con espacios o tildes; con la primera
/// entrega real, ajustarlo a lo que muestre.
pub fn mismo_archivo(en_miel: &str, elegido: &str) -> bool {
    let clave = |nombre: &str| nombre.nfd().collect::<String>().to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect::<String>();
    clave(en_miel) == clave(elegido)
}

#[cfg(test)]
mod tests;
