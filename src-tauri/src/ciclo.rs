//! El ciclo de vueltas, como `SyncLoop` (`src/core/sync/sync-loop.ts`): dispara las vueltas de
//! sincronización en los horarios que marca `Horarios`, corre la que pide el usuario y avisa cada cambio de
//! estado a la ventana.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local};
use serde::Serialize;
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::base::Base;
use crate::horarios::Horarios;
use crate::panel::iso;
use crate::vuelta::ErrorDeVuelta;

/// Dónde se anota cuándo terminó la última vuelta en los ajustes de la base.
const ULTIMA_VUELTA: &str = "ultima_vuelta";

/// El estado de la sincronización tal como lo ve la interfaz (`SyncState` de `src/shared/sync.ts`). Las
/// fechas van como texto ISO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status")]
pub enum EstadoDeLaSincronizacion {
    /// No hay sesión iniciada, así que no se sincroniza.
    #[serde(rename = "stopped")]
    Detenida,
    /// Esperando la próxima vuelta automática.
    #[serde(rename = "waiting")]
    Esperando {
        #[serde(rename = "nextAt")]
        proxima: String,
        #[serde(rename = "lastAt")]
        ultima: Option<String>,
        #[serde(rename = "lastError")]
        ultimo_error: Option<String>,
    },
    /// Hay una vuelta en curso; `manual` si la pidió el usuario.
    #[serde(rename = "running")]
    Corriendo {
        manual: bool,
        #[serde(rename = "lastAt")]
        ultima: Option<String>,
    },
    /// La sincronización automática está apagada; solo corre con el botón.
    #[serde(rename = "manualOnly")]
    SoloManual {
        #[serde(rename = "lastAt")]
        ultima: Option<String>,
        #[serde(rename = "lastError")]
        ultimo_error: Option<String>,
    },
}

/// Dónde queda anotado cuándo terminó la última vuelta, para no repetirla al reabrir la app.
pub trait HistorialDeVueltas: Send + Sync {
    fn ultima_vuelta(&self) -> Option<DateTime<Local>>;
    fn anotar_vuelta(&self, momento: DateTime<Local>) -> Result<(), String>;
}

/// El historial en la base propia, como `DatabaseSyncHistory`.
pub struct HistorialEnLaBase(pub Arc<Mutex<Base>>);

impl HistorialDeVueltas for HistorialEnLaBase {
    /// Una fecha ilegible equivale a no haber sincronizado nunca.
    fn ultima_vuelta(&self) -> Option<DateTime<Local>> {
        let guardada = self.0.lock().unwrap().ajuste(ULTIMA_VUELTA).ok()??;
        DateTime::parse_from_rfc3339(&guardada).ok().map(|fecha| fecha.with_timezone(&Local))
    }

    fn anotar_vuelta(&self, momento: DateTime<Local>) -> Result<(), String> {
        let valor = iso(momento.fixed_offset());
        let consulta = "INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)";
        self.0.lock().unwrap().escribir(|tx| tx.execute(consulta, [ULTIMA_VUELTA, valor.as_str()])).map(|_| ()).map_err(|err| err.to_string())
    }
}

/// Una vuelta de sincronización. La señal se corta si la sincronización se detiene.
pub type CorrerVuelta = Box<dyn Fn(CancellationToken) -> Pin<Box<dyn Future<Output = Result<(), ErrorDeVuelta>> + Send>> + Send + Sync>;
pub type RelojLocal = Arc<dyn Fn() -> DateTime<Local> + Send + Sync>;
type Oyente = Box<dyn Fn(&EstadoDeLaSincronizacion) + Send + Sync>;

struct Interno {
    estado: EstadoDeLaSincronizacion,
    activo: bool,
    temporizador: Option<JoinHandle<()>>,
    /// La vuelta que se dispara al abrir la app no se posterga por una pausa.
    ignorar_pausa: bool,
    corriendo: bool,
    cortar: Option<CancellationToken>,
    ultimo_error: Option<String>,
}

pub struct Ciclo {
    horarios: Mutex<Horarios>,
    vuelta: CorrerVuelta,
    historial: Box<dyn HistorialDeVueltas>,
    /// `false` deja solo las vueltas que pide el usuario.
    automatico: bool,
    reloj: RelojLocal,
    tareas: Handle,
    oyentes: Vec<Oyente>,
    interno: Mutex<Interno>,
    /// Avisa cuando termina una vuelta, a quien la espera.
    termino: Notify,
}

impl Ciclo {
    /// `tareas` es el runtime de tokio donde corren las esperas y las vueltas.
    pub fn new(
        horarios: Horarios,
        vuelta: CorrerVuelta,
        historial: Box<dyn HistorialDeVueltas>,
        automatico: bool,
        reloj: RelojLocal,
        tareas: Handle,
    ) -> Ciclo {
        Ciclo {
            horarios: Mutex::new(horarios),
            vuelta,
            historial,
            automatico,
            reloj,
            tareas,
            oyentes: vec![],
            interno: Mutex::new(Interno {
                estado: EstadoDeLaSincronizacion::Detenida,
                activo: false,
                temporizador: None,
                ignorar_pausa: false,
                corriendo: false,
                cortar: None,
                ultimo_error: None,
            }),
            termino: Notify::new(),
        }
    }

    pub fn al_cambiar(&mut self, oyente: impl Fn(&EstadoDeLaSincronizacion) + Send + Sync + 'static) {
        self.oyentes.push(Box::new(oyente));
    }

    pub fn estado(&self) -> EstadoDeLaSincronizacion {
        self.interno.lock().unwrap().estado.clone()
    }

    /// Empieza a sincronizar. Se llama cuando hay una sesión iniciada.
    pub fn empezar(self: &Arc<Self>) {
        {
            let mut interno = self.interno.lock().unwrap();
            if interno.activo {
                return;
            }
            interno.activo = true;
            interno.ultimo_error = None;
            if interno.corriendo {
                return;
            }
        }
        let proxima = self.horarios.lock().unwrap().al_abrir((self.reloj)(), self.historial.ultima_vuelta());
        self.quieto(proxima, true);
    }

    /// Deja de sincronizar y corta la vuelta en curso. Se llama cuando la sesión se cierra o se pierde.
    /// Termina cuando esa vuelta terminó: recién ahí se puede borrar la base sin que un guardado tardío la pise.
    pub async fn detener(&self) {
        {
            let mut interno = self.interno.lock().unwrap();
            interno.activo = false;
            if let Some(temporizador) = interno.temporizador.take() {
                temporizador.abort();
            }
            if let Some(cortar) = &interno.cortar {
                cortar.cancel();
            }
        }
        self.cambiar(EstadoDeLaSincronizacion::Detenida);
        self.esperar_la_vuelta_en_curso().await;
    }

    /// Vuelta pedida por el usuario: corre en el momento, a cualquier hora.
    pub async fn sincronizar_ahora(self: &Arc<Self>) -> EstadoDeLaSincronizacion {
        if self.interno.lock().unwrap().activo {
            self.correr(true).await;
        }
        self.estado()
    }

    /// Recalcula la espera con la hora actual. Se llama cuando la PC vuelve de estar suspendida: si pasó
    /// mucho desde la última vuelta, sincroniza enseguida.
    #[allow(dead_code)] // Lo llama el aviso de Windows al volver de una suspensión, que todavía no está.
    pub fn refrescar(self: &Arc<Self>) {
        {
            let interno = self.interno.lock().unwrap();
            if !interno.activo || interno.corriendo || !self.automatico {
                return;
            }
        }
        let proxima = self.horarios.lock().unwrap().al_abrir((self.reloj)(), self.historial.ultima_vuelta());
        self.armar(proxima, false);
    }

    /// Queda esperando la próxima vuelta automática, o solo el botón si están apagadas.
    fn quieto(self: &Arc<Self>, proxima: DateTime<Local>, ignorar_pausa: bool) {
        if self.automatico {
            return self.armar(proxima, ignorar_pausa);
        }
        if let Some(temporizador) = self.interno.lock().unwrap().temporizador.take() {
            temporizador.abort();
        }
        let ultimo_error = self.interno.lock().unwrap().ultimo_error.clone();
        self.cambiar(EstadoDeLaSincronizacion::SoloManual { ultima: self.ultima(), ultimo_error });
    }

    fn armar(self: &Arc<Self>, momento: DateTime<Local>, ignorar_pausa: bool) {
        let ultimo_error = {
            let mut interno = self.interno.lock().unwrap();
            if let Some(anterior) = interno.temporizador.take() {
                anterior.abort();
            }
            interno.ignorar_pausa = ignorar_pausa;
            interno.ultimo_error.clone()
        };
        let proxima = iso(momento.fixed_offset());
        self.cambiar(EstadoDeLaSincronizacion::Esperando { proxima, ultima: self.ultima(), ultimo_error });

        let espera = (momento - (self.reloj)()).to_std().unwrap_or_default();
        let ciclo = Arc::clone(self);
        let temporizador = self.tareas.spawn(async move {
            tokio::time::sleep(espera).await;
            ciclo.al_vencer();
        });
        self.interno.lock().unwrap().temporizador = Some(temporizador);
    }

    fn al_vencer(self: &Arc<Self>) {
        let ignorar_pausa = {
            let mut interno = self.interno.lock().unwrap();
            interno.temporizador = None;
            interno.ignorar_pausa
        };
        let ahora = (self.reloj)();
        let mut horarios = self.horarios.lock().unwrap();
        // Si la PC estuvo suspendida, el aviso puede llegar de noche o en una pausa: ahí no se sincroniza.
        let se_puede = horarios.es_de_dia(ahora) && (ignorar_pausa || !horarios.en_pausa(ahora));
        if !se_puede {
            let proxima = horarios.proxima_despues(ahora);
            drop(horarios);
            return self.armar(proxima, false);
        }
        drop(horarios);
        let ciclo = Arc::clone(self);
        self.tareas.spawn(async move { ciclo.correr(false).await });
    }

    /// Corre una vuelta; si ya hay una en curso, espera a que termine en lugar de arrancar otra.
    async fn correr(self: &Arc<Self>, manual: bool) {
        let cortar = CancellationToken::new();
        let ya_corria = {
            let mut interno = self.interno.lock().unwrap();
            // El temporizador o el botón la lanzaron desde otro hilo, y `detener` pudo llegar antes: ya no la
            // espera, así que no tiene que correr. Si llega después, encuentra la vuelta anotada y la corta.
            if !interno.activo {
                return;
            }
            let ya_corria = std::mem::replace(&mut interno.corriendo, true);
            if !ya_corria {
                interno.cortar = Some(cortar.clone());
            }
            ya_corria
        };
        if ya_corria {
            return self.esperar_la_vuelta_en_curso().await;
        }
        self.correr_la_vuelta(manual, cortar).await;
        self.interno.lock().unwrap().corriendo = false;
        self.termino.notify_waiters();
    }

    async fn correr_la_vuelta(self: &Arc<Self>, manual: bool, cortar: CancellationToken) {
        if let Some(temporizador) = self.interno.lock().unwrap().temporizador.take() {
            temporizador.abort();
        }
        self.cambiar(EstadoDeLaSincronizacion::Corriendo { manual, ultima: self.ultima() });

        // Solo cuenta como sincronización una vuelta que terminó, aunque haya fallado alguna sección. Si falló
        // entera no se anota: al reabrir la app se vuelve a intentar enseguida.
        let resultado = (self.vuelta)(cortar.clone()).await;
        let completa = matches!(resultado, Ok(()) | Err(ErrorDeVuelta::Incompleta { .. }));
        self.interno.lock().unwrap().ultimo_error = resultado.err().map(|err| err.to_string());

        self.interno.lock().unwrap().cortar = None;
        let terminada = (self.reloj)();
        if completa && !cortar.is_cancelled() {
            if let Err(err) = self.historial.anotar_vuelta(terminada) {
                self.interno.lock().unwrap().ultimo_error.get_or_insert(err);
            }
        }

        if self.interno.lock().unwrap().activo {
            let proxima = self.horarios.lock().unwrap().proxima_despues(terminada);
            self.quieto(proxima, false);
        } else {
            self.cambiar(EstadoDeLaSincronizacion::Detenida);
        }
    }

    async fn esperar_la_vuelta_en_curso(&self) {
        loop {
            let termino = self.termino.notified();
            if !self.interno.lock().unwrap().corriendo {
                return;
            }
            termino.await;
        }
    }

    fn ultima(&self) -> Option<String> {
        self.historial.ultima_vuelta().map(|momento| iso(momento.fixed_offset()))
    }

    fn cambiar(&self, estado: EstadoDeLaSincronizacion) {
        self.interno.lock().unwrap().estado = estado.clone();
        for oyente in &self.oyentes {
            oyente(&estado);
        }
    }
}

#[cfg(test)]
mod tests;
