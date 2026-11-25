//! La conexión con Google Calendar desde Cuenta, como `CalendarService` (`src/core/calendar/calendar-service.ts`):
//! conectar, desconectar y cargar las entregas después de cada vuelta. Las cargas no se pisan: si se pide una
//! mientras corre otra, se hace una más al terminar.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tokio_util::sync::CancellationToken;

use super::google::{CuentaDeGoogle, ErrorDeGoogle, Sobrante};
use crate::ciclo::RelojLocal;
use crate::panel::iso;

/// La conexión con Google Calendar, como la ve la sección de Cuenta (`CalendarState`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum EstadoDelCalendario {
    /// Esta versión no tiene cliente de Google: no se puede conectar.
    Unavailable,
    Disconnected,
    /// Se desconectó, pero el calendario "Colmena" quedó en Google: no había internet, o Google ya no daba permiso.
    Leftover { reason: Sobrante },
    /// Se abrió el navegador para autorizar a Colmena.
    Connecting,
    /// `error`: la última carga falló; se vuelve a intentar después de la próxima vuelta.
    #[serde(rename_all = "camelCase")]
    Connected { email: Option<String>, eventos: i64, synced_at: Option<String>, error: Option<String> },
    /// Google quitó el permiso (se revocó, o se cambió la contraseña): hay que volver a conectar.
    #[serde(rename_all = "camelCase")]
    Expired { email: Option<String>, synced_at: Option<String> },
}

/// La cuenta de Google y su permiso. Lo cumple `PermisoDeGoogle`, con el navegador para conectar.
pub trait CuentaDeGoogleConectable: Send + Sync {
    fn cuenta(&self) -> Option<CuentaDeGoogle>;
    fn anotar_la_carga(&self, synced_at: &str) -> Result<(), ErrorDeGoogle>;
    fn desconectar(&self, sobrante: Option<Sobrante>, calendar_id: Option<String>) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
    /// Abre el navegador para autorizar y espera la respuesta. Se corta con `cancelar`.
    fn ingresar(&self, cancelar: CancellationToken) -> impl Future<Output = Result<(), String>> + Send;
}

/// Lo que se carga en el calendario. Lo cumple `CargaDelCalendario`.
pub trait CargaDeEntregas: Send + Sync {
    fn correr(&self) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
    fn cantidad(&self) -> i64;
    fn olvidar(&self) -> Result<(), ErrorDeGoogle>;
    fn borrar(&self) -> impl Future<Output = Result<(), ErrorDeGoogle>> + Send;
}

type Oyente = Box<dyn Fn(&EstadoDelCalendario) + Send + Sync>;

pub struct CalendarioDeLaCuenta<G, C> {
    /// `None` si la app no tiene cliente de Google: la sección queda escondida.
    google: Option<G>,
    carga: C,
    reloj: RelojLocal,
    estado: Mutex<EstadoDelCalendario>,
    oyentes: Mutex<Vec<Oyente>>,
    cancelar_el_ingreso: Mutex<Option<CancellationToken>>,
    /// Una carga a la vez; desconectar también la toma, para no cargar en el medio.
    turno: tokio::sync::Mutex<()>,
    /// Se pidió una carga que todavía no empezó.
    pedida: AtomicBool,
    desconectando: AtomicBool,
}

impl<G: CuentaDeGoogleConectable, C: CargaDeEntregas> CalendarioDeLaCuenta<G, C> {
    pub fn new(google: Option<G>, carga: C, reloj: RelojLocal) -> Self {
        let estado = if google.is_some() { EstadoDelCalendario::Disconnected } else { EstadoDelCalendario::Unavailable };
        CalendarioDeLaCuenta {
            google,
            carga,
            reloj,
            estado: Mutex::new(estado),
            oyentes: Mutex::default(),
            cancelar_el_ingreso: Mutex::default(),
            turno: tokio::sync::Mutex::default(),
            pedida: AtomicBool::new(false),
            desconectando: AtomicBool::new(false),
        }
    }

    pub fn estado(&self) -> EstadoDelCalendario {
        self.estado.lock().unwrap().clone()
    }

    pub fn al_cambiar(&self, oyente: impl Fn(&EstadoDelCalendario) + Send + Sync + 'static) {
        self.oyentes.lock().unwrap().push(Box::new(oyente));
    }

    /// Al abrir la app: sigue como quedó (conectada, con el permiso vencido o con el calendario sin borrar). Si quedó
    /// conectada, hay que cargar: devuelve si hace falta.
    pub fn empezar(&self) -> bool {
        let Some(cuenta) = self.google.as_ref().and_then(G::cuenta) else { return false };
        if let Some(reason) = cuenta.leftover {
            self.cambiar(EstadoDelCalendario::Leftover { reason });
            return false;
        }
        if cuenta.refresh.is_none() {
            self.cambiar(EstadoDelCalendario::Expired { email: cuenta.email, synced_at: cuenta.synced_at });
            return false;
        }
        self.cambiar(EstadoDelCalendario::Connected { email: cuenta.email, eventos: self.carga.cantidad(), synced_at: cuenta.synced_at, error: None });
        true
    }

    /// "Conectar": autorizar en el navegador y, si sale bien, cargar enseguida.
    pub async fn conectar(&self) {
        let Some(google) = &self.google else { return };
        let cancelar = CancellationToken::new();
        let anterior = {
            let mut estado = self.estado.lock().unwrap();
            if *estado == EstadoDelCalendario::Connecting {
                return;
            }
            std::mem::replace(&mut *estado, EstadoDelCalendario::Connecting)
        };
        *self.cancelar_el_ingreso.lock().unwrap() = Some(cancelar.clone());
        self.avisar(&EstadoDelCalendario::Connecting);
        let ingreso = google.ingresar(cancelar).await;
        *self.cancelar_el_ingreso.lock().unwrap() = None;
        if ingreso.is_err() {
            // Cancelado, o se cerró el navegador sin autorizar: queda como estaba.
            return self.cambiar(anterior);
        }
        let cuenta = google.cuenta();
        // Otra cuenta arma su propio calendario: los eventos anotados eran del otro.
        if cuenta.as_ref().is_none_or(|c| c.calendar_id.is_none()) {
            if let Err(err) = self.carga.olvidar() {
                eprintln!("No se pudieron olvidar los eventos de la otra cuenta: {}", err.mensaje());
            }
        }
        let email = cuenta.and_then(|c| c.email);
        self.cambiar(EstadoDelCalendario::Connected { email, eventos: self.carga.cantidad(), synced_at: None, error: None });
        self.cargar().await;
    }

    pub fn cancelar(&self) {
        if let Some(cancelar) = self.cancelar_el_ingreso.lock().unwrap().as_ref() {
            cancelar.cancel();
        }
    }

    /// "Desconectar", y también antes de borrar los datos de la cuenta: borra de Google el calendario "Colmena" entero y
    /// el permiso. Si el calendario no se puede borrar (sin internet, o sin permiso), queda anotado para avisar que hay
    /// que borrarlo a mano.
    pub async fn desconectar(&self) {
        let Some(google) = &self.google else { return };
        self.cancelar();
        // Ninguna carga arranca mientras se desconecta: una que creara el calendario en el medio dejaría otro "Colmena"
        // sin dueño.
        self.desconectando.store(true, Ordering::SeqCst);
        let _turno = self.turno.lock().await;
        let resultado = async {
            let Some(cuenta) = google.cuenta().filter(|c| c.leftover.is_none()) else { return Ok(()) };
            let sobrante = match self.carga.borrar().await {
                Ok(()) => None,
                Err(err) => {
                    let _ = self.carga.olvidar();
                    Some(if err.es_permiso_vencido() { Sobrante::Expired } else { Sobrante::Offline })
                }
            };
            // El id del calendario que quedó se guarda: volver a conectar la misma cuenta lo sigue usando.
            google.desconectar(sobrante, cuenta.calendar_id).await?;
            self.cambiar(match sobrante {
                Some(reason) => EstadoDelCalendario::Leftover { reason },
                None => EstadoDelCalendario::Disconnected,
            });
            Ok::<_, ErrorDeGoogle>(())
        }
        .await;
        if let Err(err) = resultado {
            eprintln!("No se pudo desconectar Google Calendar: {}", err.mensaje());
        }
        self.desconectando.store(false, Ordering::SeqCst);
    }

    /// "Ya lo borré": el calendario que quedó en Google ya no está.
    pub async fn descartar(&self) {
        if !matches!(self.estado(), EstadoDelCalendario::Leftover { .. }) {
            return;
        }
        if let Some(google) = &self.google {
            if let Err(err) = google.desconectar(None, None).await {
                eprintln!("No se pudo olvidar la cuenta de Google: {}", err.mensaje());
            }
        }
        self.cambiar(EstadoDelCalendario::Disconnected);
    }

    /// Después de cada vuelta, al conectar y cuando la persona cambia un recordatorio. Solo con una cuenta conectada.
    pub async fn cargar(&self) {
        self.pedida.store(true, Ordering::SeqCst);
        // Si hay una corriendo, se espera: al terminar, ella hace una más con lo pedido.
        let _turno = self.turno.lock().await;
        while self.pedida.swap(false, Ordering::SeqCst) {
            if !matches!(self.estado(), EstadoDelCalendario::Connected { .. }) || self.desconectando.load(Ordering::SeqCst) {
                return;
            }
            self.una_carga().await;
        }
    }

    async fn una_carga(&self) {
        let resultado = self.carga.correr().await;
        let EstadoDelCalendario::Connected { email, synced_at, .. } = self.estado() else { return };
        match resultado {
            Ok(()) => {
                let ahora = iso((self.reloj)().fixed_offset());
                if let Some(Err(err)) = self.google.as_ref().map(|g| g.anotar_la_carga(&ahora)) {
                    eprintln!("No se pudo anotar la carga en Google Calendar: {}", err.mensaje());
                }
                self.cambiar(EstadoDelCalendario::Connected { email, eventos: self.carga.cantidad(), synced_at: Some(ahora), error: None });
            }
            Err(err) if err.es_permiso_vencido() => self.cambiar(EstadoDelCalendario::Expired { email, synced_at }),
            Err(err) => {
                eprintln!("No se pudo cargar en Google Calendar: {}", err.mensaje());
                let error = Some("No se pudo cargar en Google Calendar. Se vuelve a intentar después de la próxima vuelta.".into());
                self.cambiar(EstadoDelCalendario::Connected { email, eventos: self.carga.cantidad(), synced_at, error });
            }
        }
    }

    fn cambiar(&self, estado: EstadoDelCalendario) {
        *self.estado.lock().unwrap() = estado.clone();
        self.avisar(&estado);
    }

    fn avisar(&self, estado: &EstadoDelCalendario) {
        for oyente in self.oyentes.lock().unwrap().iter() {
            oyente(estado);
        }
    }
}

#[cfg(test)]
mod tests;
