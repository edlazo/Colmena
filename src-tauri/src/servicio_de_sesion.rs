//! La sesión de la cuenta, como `AuthService` (`src/core/auth/auth-service.ts`): retomarla al abrir la
//! app, entrar con lo que escribió el usuario y salir. Nunca corren dos a la vez: la que llega mientras
//! otra está en curso recibe el resultado de esa.

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::Serialize;

use crate::base::ErrorDeBase;
use std::sync::Arc;

use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::cliente::{ClienteMiel, ErrorDeLectura, PaginaPrincipal, PaginasDeMiel, ResultadoDeIngreso};
use crate::paginas::{BandejaDeEntrada, CarpetaMaterial, Evento, MensajeCompleto, PasoHistorial, Practica, PublicacionForo, TemaForo};
use crate::credenciales::{ArchivoDeCredenciales, Credenciales, Sitio};
use crate::cuenta::DatosDeLaCuenta;
use crate::freno::Clase;
use crate::sesion_frenada::{ErrorDePedido, SesionDeMiel};

/// El estado de la sesión tal como lo ve la interfaz (`AuthState` de `src/shared/auth.ts`). `nombre` es
/// el de la persona como lo muestra MIeL; llega con la primera vuelta, así que al principio puede faltar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status")]
pub enum EstadoDeSesion {
    /// No hay credenciales cargadas. `detalle` explica un intento que falló sin respuesta de MIeL.
    #[serde(rename = "signedOut")]
    Afuera {
        #[serde(skip_serializing_if = "Option::is_none")]
        detalle: Option<String>,
    },
    #[serde(rename = "signingIn")]
    Entrando { usuario: String },
    #[serde(rename = "signedIn")]
    Adentro {
        usuario: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        nombre: Option<String>,
    },
    /// MIeL rechazó usuario o contraseña. La app no reintenta sola. `manual` si fue lo que el usuario
    /// acababa de escribir; si no, eran las credenciales guardadas.
    #[serde(rename = "rejected")]
    Rechazado { usuario: String, manual: bool },
    #[serde(rename = "blocked")]
    Bloqueado { usuario: String },
    /// Hay credenciales guardadas pero no se pudo hablar con MIeL.
    #[serde(rename = "offline")]
    SinConexion {
        usuario: String,
        detalle: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        nombre: Option<String>,
    },
}

/// Por qué falló una operación, explicado como en Electron.
enum Fallo {
    Miel(ErrorDePedido),
    Interno(String),
}

impl Fallo {
    fn mensaje(&self) -> String {
        match self {
            Fallo::Miel(err) => err.mensaje(),
            Fallo::Interno(detalle) => format!("Error interno: {detalle}"),
        }
    }
}

impl From<ErrorDePedido> for Fallo {
    fn from(err: ErrorDePedido) -> Self {
        Fallo::Miel(err)
    }
}

impl From<io::Error> for Fallo {
    fn from(err: io::Error) -> Self {
        Fallo::Interno(err.to_string())
    }
}

impl From<ErrorDeBase> for Fallo {
    fn from(err: ErrorDeBase) -> Self {
        Fallo::Interno(err.to_string())
    }
}

enum Operacion {
    Retomar,
    Entrar(Credenciales),
    Salir,
}

pub type OrigenDe = Box<dyn Fn(Sitio) -> String + Send + Sync>;
type Oyente = Box<dyn Fn(&EstadoDeSesion) + Send + Sync>;

/// Lo que se usa de a una operación por vez.
struct Interno<C> {
    cliente: ClienteMiel<C>,
    credenciales: ArchivoDeCredenciales,
    /// A qué dirección apunta cada MIeL: el de la carrera, el de ingreso o el falso.
    origen_de: OrigenDe,
}

impl<C: SesionDeMiel> Interno<C> {
    /// Apunta la sesión al MIeL elegido; se llama antes de hablar con MIeL.
    fn usar_sitio(&mut self, sitio: Sitio) {
        let origen = (self.origen_de)(sitio);
        self.cliente.sesion().canal().cambiar_origen(&origen);
    }

    fn olvidar(&mut self) -> Result<(), Fallo> {
        self.credenciales.borrar()?;
        self.cliente.sesion().canal().borrar()?;
        Ok(())
    }
}

pub struct ServicioDeSesion<C> {
    interno: tokio::sync::Mutex<Interno<C>>,
    datos: Box<dyn DatosDeLaCuenta>,
    estado: Mutex<EstadoDeSesion>,
    /// Cuántas operaciones terminaron: la que esperó a otra lo ve cambiado y no corre.
    terminadas: AtomicU64,
    oyentes: Vec<Oyente>,
    /// Cuántas cosas de la persona (una entrega) están en curso: la bajada del material les cede el cliente.
    prioridad: watch::Sender<usize>,
}

/// Cuántas veces un archivo puede ceder el cliente antes de quedar para la próxima vuelta.
const MAX_CESIONES: u32 = 3;

/// Mientras vive, la bajada del material no usa el cliente.
pub struct Prioridad<'a>(&'a watch::Sender<usize>);

impl Drop for Prioridad<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|cuantas| *cuantas -= 1);
    }
}

impl<C: SesionDeMiel> ServicioDeSesion<C> {
    pub fn new(
        cliente: ClienteMiel<C>,
        credenciales: ArchivoDeCredenciales,
        datos: Box<dyn DatosDeLaCuenta>,
        origen_de: OrigenDe,
    ) -> ServicioDeSesion<C> {
        ServicioDeSesion {
            interno: tokio::sync::Mutex::new(Interno { cliente, credenciales, origen_de }),
            datos,
            estado: Mutex::new(EstadoDeSesion::Afuera { detalle: None }),
            terminadas: AtomicU64::new(0),
            oyentes: vec![],
            prioridad: watch::Sender::new(0),
        }
    }

    pub fn estado(&self) -> EstadoDeSesion {
        self.estado.lock().unwrap().clone()
    }

    pub fn al_cambiar(&mut self, oyente: impl Fn(&EstadoDeSesion) + Send + Sync + 'static) {
        self.oyentes.push(Box::new(oyente));
    }

    /// Retoma la sesión con lo guardado en la PC. Se llama al abrir la app y cuando el usuario toca
    /// "Reintentar".
    pub async fn retomar(&self) -> EstadoDeSesion {
        self.de_a_una(Operacion::Retomar).await
    }

    /// Inicio de sesión con los datos que el usuario acaba de escribir.
    pub async fn entrar(&self, usuario: String, clave: String, sitio: Sitio) -> EstadoDeSesion {
        self.de_a_una(Operacion::Entrar(Credenciales { usuario, clave, sitio })).await
    }

    /// Olvida las credenciales y la sesión guardadas en esta PC, y borra los datos de la cuenta.
    pub async fn salir(&self) -> EstadoDeSesion {
        self.de_a_una(Operacion::Salir).await
    }

    /// Presta el cliente para un pedido de la vuelta, sin mezclarse con entrar, retomar o salir: si hay una
    /// de esas operaciones en curso, espera a que termine.
    pub async fn con_el_cliente<T>(&self, usar: impl AsyncFnOnce(&mut ClienteMiel<C>) -> T) -> T {
        usar(&mut self.interno.lock().await.cliente).await
    }

    /// Lo de la persona va primero. Los pedidos salen de a uno, así que una entrega esperaría a que termine el archivo
    /// que se esté bajando; en Electron salen en paralelo.
    pub fn con_prioridad(&self) -> Prioridad<'_> {
        self.prioridad.send_modify(|cuantas| *cuantas += 1);
        Prioridad(&self.prioridad)
    }

    /// Baja un archivo del material, cediendo el cliente a lo de la persona: el archivo en camino se corta, sin contar
    /// como error, y se vuelve a pedir cuando ella termina. Cada pedido cuenta para el freno, y dentro de una vuelta
    /// pedir pocas veces la misma página ya lo hace saltar: ahí no se vuelve a pedir, y aparte, hasta `MAX_CESIONES`
    /// veces. Lo que queda sin bajar se intenta en la próxima vuelta, sin gastar un intento.
    pub async fn bajar(&self, ruta: &str, clase: Clase, cancelar: &CancellationToken) -> Result<Vec<u8>, ErrorDeLectura> {
        let mut cesiones = 0;
        loop {
            let mut prioridad = self.prioridad.subscribe();
            tokio::select! {
                () = async { drop(prioridad.wait_for(|cuantas| *cuantas == 0).await) } => {}
                () = cancelar.cancelled() => return Err(ErrorDePedido::Cancelado.into()),
            }
            let mut interno = self.interno.lock().await;
            // Mientras esperaba su turno pudo llegar algo de la persona.
            if *prioridad.borrow() > 0 {
                continue;
            }
            let corte = cancelar.child_token();
            let resultado = {
                let bajada = interno.cliente.bajar(ruta, clase, &corte);
                tokio::pin!(bajada);
                tokio::select! {
                    resultado = &mut bajada => resultado,
                    () = async { drop(prioridad.wait_for(|cuantas| *cuantas > 0).await) } => {
                        corte.cancel();
                        bajada.await
                    }
                }
            };
            // Si llegó entero justo antes del corte, sirve.
            if resultado.is_ok() || !corte.is_cancelled() || cancelar.is_cancelled() {
                return resultado;
            }
            cesiones += 1;
            if clase == Clase::Vuelta || cesiones >= MAX_CESIONES {
                return resultado;
            }
        }
    }

    /// Después de cada vuelta: si llegó el nombre de la persona (o cambió), la interfaz se entera.
    #[allow(dead_code)] // Lo llaman las vueltas, que todavía no están en Rust.
    pub fn refrescar_nombre(&self) {
        let estado = self.estado();
        let nombre = match &estado {
            EstadoDeSesion::Adentro { nombre, .. } | EstadoDeSesion::SinConexion { nombre, .. } => nombre.clone(),
            _ => return,
        };
        if nombre != self.nombre_guardado() {
            self.cambiar(estado);
        }
    }

    async fn de_a_una(&self, operacion: Operacion) -> EstadoDeSesion {
        let vistas = self.terminadas.load(Ordering::SeqCst);
        let mut interno = self.interno.lock().await;
        // Mientras esperaba terminó otra: recibe el resultado de esa.
        if self.terminadas.load(Ordering::SeqCst) != vistas {
            return self.estado();
        }
        let estado = match operacion {
            Operacion::Retomar => self.retomar_con(&mut interno).await,
            Operacion::Entrar(credenciales) => self.entrar_con(&mut interno, credenciales).await,
            Operacion::Salir => self.salir_con(&mut interno),
        };
        self.terminadas.fetch_add(1, Ordering::SeqCst);
        estado
    }

    async fn retomar_con(&self, interno: &mut Interno<C>) -> EstadoDeSesion {
        let Some(guardadas) = interno.credenciales.cargar() else {
            // Sin credenciales no queda nada para retomar; unas cookies sueltas no sirven de nada.
            let _ = interno.cliente.sesion().canal().borrar();
            return self.cambiar(EstadoDeSesion::Afuera { detalle: None });
        };
        self.cambiar(EstadoDeSesion::Entrando { usuario: guardadas.usuario.clone() });
        interno.usar_sitio(guardadas.sitio);
        match self.retomar_sesion(interno, &guardadas).await {
            Ok(estado) => estado,
            Err(fallo) => {
                let estado = EstadoDeSesion::SinConexion { usuario: guardadas.usuario, detalle: fallo.mensaje(), nombre: None };
                self.cambiar(estado)
            }
        }
    }

    async fn retomar_sesion(&self, interno: &mut Interno<C>, guardadas: &Credenciales) -> Result<EstadoDeSesion, Fallo> {
        // La sesión de MIeL vence sola de un día para el otro; si sigue viva no hace falta entrar de nuevo.
        if interno.cliente.sesion().canal().tiene_cookies() && interno.cliente.sesion_viva().await? {
            self.datos.reclamar(&clave_de_la_cuenta(guardadas))?;
            return Ok(self.cambiar(EstadoDeSesion::Adentro { usuario: guardadas.usuario.clone(), nombre: None }));
        }
        self.ingresar(interno, guardadas, false).await
    }

    async fn entrar_con(&self, interno: &mut Interno<C>, credenciales: Credenciales) -> EstadoDeSesion {
        self.cambiar(EstadoDeSesion::Entrando { usuario: credenciales.usuario.clone() });
        interno.usar_sitio(credenciales.sitio);
        match self.ingresar(interno, &credenciales, true).await {
            Ok(estado) => estado,
            Err(fallo) => self.cambiar(EstadoDeSesion::Afuera { detalle: Some(fallo.mensaje()) }),
        }
    }

    fn salir_con(&self, interno: &mut Interno<C>) -> EstadoDeSesion {
        match interno.olvidar().and_then(|()| Ok(self.datos.borrar()?)) {
            Ok(()) => self.cambiar(EstadoDeSesion::Afuera { detalle: None }),
            // La sesión se da por cerrada igual: la interfaz no puede seguir en "Conectado". Si quedaron
            // datos, la próxima cuenta que entre los borra antes de usar la base.
            Err(fallo) => self.cambiar(EstadoDeSesion::Afuera {
                detalle: Some(format!("La sesión se cerró, pero no se pudo borrar todo de esta PC: {}", fallo.mensaje())),
            }),
        }
    }

    async fn ingresar(&self, interno: &mut Interno<C>, credenciales: &Credenciales, manual: bool) -> Result<EstadoDeSesion, Fallo> {
        let usuario = credenciales.usuario.clone();
        let resultado = interno.cliente.ingresar(&credenciales.usuario, &credenciales.clave).await?;
        if resultado == ResultadoDeIngreso::Aceptado {
            self.datos.reclamar(&clave_de_la_cuenta(credenciales))?;
            interno.credenciales.guardar(credenciales)?;
            interno.cliente.sesion().canal().guardar()?;
            return Ok(self.cambiar(EstadoDeSesion::Adentro { usuario, nombre: None }));
        }
        // Credenciales rechazadas: se borran para que ningún reintento automático pueda bloquear la
        // cuenta. Los datos de la cuenta se conservan: puede ser solo un cambio de contraseña.
        interno.olvidar()?;
        Ok(self.cambiar(match resultado {
            ResultadoDeIngreso::Rechazado => EstadoDeSesion::Rechazado { usuario, manual },
            _ => EstadoDeSesion::Bloqueado { usuario },
        }))
    }

    /// El nombre guardado de la persona. Uno vacío no cuenta: la interfaz muestra el usuario.
    fn nombre_guardado(&self) -> Option<String> {
        self.datos.nombre().filter(|nombre| !nombre.is_empty())
    }

    /// Con sesión, el estado lleva el nombre guardado: la interfaz lo muestra en vez del usuario.
    fn cambiar(&self, mut estado: EstadoDeSesion) -> EstadoDeSesion {
        if let EstadoDeSesion::Adentro { nombre, .. } | EstadoDeSesion::SinConexion { nombre, .. } = &mut estado {
            *nombre = self.nombre_guardado();
        }
        *self.estado.lock().unwrap() = estado.clone();
        for oyente in &self.oyentes {
            oyente(&estado);
        }
        estado
    }
}

/// Las páginas que lee la vuelta, pedidas con la sesión del servicio de a una por vez.
pub struct PaginasDeLaSesion<C>(pub Arc<ServicioDeSesion<C>>);

impl<C: SesionDeMiel> PaginasDeMiel for PaginasDeLaSesion<C> {
    async fn pagina_principal(&mut self, cancelar: &CancellationToken) -> Result<PaginaPrincipal, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.pagina_principal(cancelar).await).await
    }

    async fn bandeja(&mut self, id: &str, cancelar: &CancellationToken) -> Result<BandejaDeEntrada, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.bandeja(id, cancelar).await).await
    }

    async fn temas(&mut self, id: &str, cancelar: &CancellationToken) -> Result<Vec<TemaForo>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.temas(id, cancelar).await).await
    }

    async fn practicas(&mut self, id: &str, cancelar: &CancellationToken) -> Result<Vec<Practica>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.practicas(id, cancelar).await).await
    }

    async fn practica(&mut self, id: &str, practica: &str, cancelar: &CancellationToken) -> Result<Vec<PasoHistorial>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.practica(id, practica, cancelar).await).await
    }

    async fn calendario(&mut self, cancelar: &CancellationToken) -> Result<Vec<Evento>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.calendario(cancelar).await).await
    }

    async fn material(&mut self, id: &str, cancelar: &CancellationToken) -> Result<Vec<CarpetaMaterial>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.material(id, cancelar).await).await
    }

    async fn mensaje(&mut self, id: &str, mensaje: &str, cancelar: &CancellationToken) -> Result<MensajeCompleto, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.mensaje(id, mensaje, cancelar).await).await
    }

    async fn tema(&mut self, id: &str, tema: &str, cancelar: &CancellationToken) -> Result<Vec<PublicacionForo>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.tema(id, tema, cancelar).await).await
    }
}

/// De quién son los datos guardados. El mismo usuario en el MIeL de ingreso es otra cuenta: sus datos
/// no se mezclan. Las del MIeL de la carrera quedan solo con el usuario.
fn clave_de_la_cuenta(credenciales: &Credenciales) -> String {
    match credenciales.sitio {
        Sitio::Ingreso => format!("ingreso:{}", credenciales.usuario),
        Sitio::Miel => credenciales.usuario.clone(),
    }
}

#[cfg(test)]
mod tests;
