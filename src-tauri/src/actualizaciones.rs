//! Las versiones nuevas de la app, como `UpdateService` (`src/main/updates.ts`): se buscan al abrir la app y una vez
//! por día, y se bajan en segundo plano. Lista una, se instala con "Actualizar" o sola al salir de la app, nunca
//! durante una entrega.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::Notify;

use crate::ciclo::RelojLocal;
use crate::panel::iso;

/// Además de al abrir la app, se busca una versión nueva una vez por día.
pub const CADA_DIA: Duration = Duration::from_secs(24 * 60 * 60);

/// Si una búsqueda falla (al arrancar Windows a veces todavía no hay red), se reintenta al rato.
pub const REINTENTO: Duration = Duration::from_secs(15 * 60);

/// Como `UpdateState`. `current` es la versión instalada; `latest`, la nueva que se está bajando o que ya está lista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum EstadoDeActualizacion {
    /// En desarrollo: solo la app instalada se actualiza.
    Disabled { current: String },
    #[serde(rename_all = "camelCase")]
    Idle { current: String, checked_at: Option<String> },
    Checking { current: String },
    Downloading { current: String, latest: String, percent: u8 },
    /// Bajada y lista: se instala con "Actualizar", o sola la próxima vez que se sale de la app.
    Ready { current: String, latest: String },
    #[serde(rename_all = "camelCase")]
    Error { current: String, checked_at: Option<String>, error: String },
}

/// Lo que se usa del actualizador de Tauri. Se queda con la versión que encontró y con lo que bajó.
pub trait Actualizador: Send + Sync + 'static {
    /// La versión nueva, si hay una.
    fn buscar(&self) -> impl Future<Output = Result<Option<String>, String>> + Send;
    /// Baja la versión que encontró `buscar` y revisa su firma. `progreso` recibe cuánto lleva, de 0 a 100.
    fn bajar(&self, progreso: impl Fn(u8) + Send) -> impl Future<Output = Result<(), String>> + Send;
    /// Corre el instalador y cierra la app. Con `reabrir`, el instalador la vuelve a abrir al terminar.
    fn instalar(&self, reabrir: bool) -> Result<(), String>;
}

type Oyente = Box<dyn Fn(&EstadoDeActualizacion) + Send + Sync>;

pub struct ActualizacionesDeLaApp<A> {
    /// `None` en desarrollo: no hay versiones publicadas que buscar.
    actualizador: Option<A>,
    actual: String,
    reloj: RelojLocal,
    /// Si hay una entrega en curso: instalar cierra la app y la cortaría.
    entregando: Box<dyn Fn() -> bool + Send + Sync>,
    estado: Mutex<EstadoDeActualizacion>,
    oyentes: Mutex<Vec<Oyente>>,
    al_estar_lista: Mutex<Option<Box<dyn Fn(&str) + Send + Sync>>>,
    /// Un "Buscar actualizaciones" falló: la búsqueda automática se reintenta al rato.
    fallo: Notify,
}

impl<A: Actualizador> ActualizacionesDeLaApp<A> {
    pub fn new(actualizador: Option<A>, actual: String, reloj: RelojLocal, entregando: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let estado = match actualizador {
            Some(_) => EstadoDeActualizacion::Idle { current: actual.clone(), checked_at: None },
            None => EstadoDeActualizacion::Disabled { current: actual.clone() },
        };
        ActualizacionesDeLaApp {
            actualizador,
            actual,
            reloj,
            entregando: Box::new(entregando),
            estado: Mutex::new(estado),
            oyentes: Mutex::default(),
            al_estar_lista: Mutex::default(),
            fallo: Notify::new(),
        }
    }

    pub fn estado(&self) -> EstadoDeActualizacion {
        self.estado.lock().unwrap().clone()
    }

    pub fn al_cambiar(&self, oyente: impl Fn(&EstadoDeActualizacion) + Send + Sync + 'static) {
        self.oyentes.lock().unwrap().push(Box::new(oyente));
    }

    /// Avisa que hay una versión lista para instalar.
    pub fn al_estar_lista(&self, aviso: impl Fn(&str) + Send + Sync + 'static) {
        *self.al_estar_lista.lock().unwrap() = Some(Box::new(aviso));
    }

    /// Busca al abrir la app y después una vez por día; si falla, al rato. No termina nunca.
    pub async fn correr(&self) {
        if self.actualizador.is_none() {
            return;
        }
        self.buscar().await;
        loop {
            let espera = if matches!(self.estado(), EstadoDeActualizacion::Error { .. }) { REINTENTO } else { CADA_DIA };
            tokio::select! {
                _ = tokio::time::sleep(espera) => {
                    self.buscar().await;
                }
                // Falló un "Buscar actualizaciones": la próxima búsqueda es al rato, no al otro día.
                _ = self.fallo.notified() => {}
            }
        }
    }

    /// "Buscar actualizaciones", y la búsqueda automática. Si hay una versión nueva, la baja. Mientras busca o baja
    /// una, o si ya hay una lista, no vuelve a buscar.
    pub async fn buscar(&self) -> EstadoDeActualizacion {
        let Some(actualizador) = &self.actualizador else { return self.estado() };
        {
            let mut estado = self.estado.lock().unwrap();
            if !matches!(*estado, EstadoDeActualizacion::Idle { .. } | EstadoDeActualizacion::Error { .. }) {
                return estado.clone();
            }
            *estado = EstadoDeActualizacion::Checking { current: self.actual.clone() };
        }
        self.avisar(&EstadoDeActualizacion::Checking { current: self.actual.clone() });
        let resultado = async {
            let Some(nueva) = actualizador.buscar().await? else {
                self.cambiar(EstadoDeActualizacion::Idle { current: self.actual.clone(), checked_at: Some(self.ahora()) });
                return Ok(());
            };
            let bajando = |percent| EstadoDeActualizacion::Downloading { current: self.actual.clone(), latest: nueva.clone(), percent };
            self.cambiar(bajando(0));
            actualizador
                .bajar(|percent| {
                    // Avisa solo cuando cambia el número: la bajada llega en miles de pedazos.
                    let mut estado = self.estado.lock().unwrap();
                    if matches!(&*estado, EstadoDeActualizacion::Downloading { percent: antes, .. } if *antes != percent) {
                        *estado = bajando(percent);
                        drop(estado);
                        self.avisar(&bajando(percent));
                    }
                })
                .await?;
            self.cambiar(EstadoDeActualizacion::Ready { current: self.actual.clone(), latest: nueva.clone() });
            if let Some(aviso) = self.al_estar_lista.lock().unwrap().as_ref() {
                aviso(&nueva);
            }
            Ok::<_, String>(())
        }
        .await;
        if let Err(error) = resultado {
            self.fallar(error);
        }
        self.estado()
    }

    /// Si "Actualizar" puede instalar ahora: hay una versión lista y no hay una entrega en curso.
    pub fn se_puede_instalar(&self) -> bool {
        self.actualizador.is_some() && matches!(self.estado(), EstadoDeActualizacion::Ready { .. }) && !(self.entregando)()
    }

    /// "Actualizar": cierra la app, instala la versión nueva sin preguntar y la vuelve a abrir. Nunca durante una
    /// entrega: la versión queda lista y se instala con el próximo "Actualizar" o al salir. Si sale bien, no vuelve.
    pub fn instalar(&self) -> bool {
        self.instalar_y_cerrar(true)
    }

    /// Al salir de la app porque la persona quiso: si hay una versión lista, se instala sin volver a abrir la app.
    pub fn al_salir(&self) {
        self.instalar_y_cerrar(false);
    }

    fn instalar_y_cerrar(&self, reabrir: bool) -> bool {
        let Some(actualizador) = self.actualizador.as_ref().filter(|_| self.se_puede_instalar()) else { return false };
        match actualizador.instalar(reabrir) {
            Ok(()) => true,
            Err(err) => {
                // Ya no está lista: al salir no se vuelve a intentar con un instalador que acaba de fallar.
                self.fallar(format!("no se pudo instalar: {err}"));
                false
            }
        }
    }

    fn fallar(&self, error: String) {
        // El detalle (dirección, estado HTTP) va al registro; la ventana muestra un texto llano.
        eprintln!("No se pudo actualizar Colmena: {error}");
        self.cambiar(EstadoDeActualizacion::Error { current: self.actual.clone(), checked_at: Some(self.ahora()), error });
        self.fallo.notify_one();
    }

    fn ahora(&self) -> String {
        iso((self.reloj)().fixed_offset())
    }

    fn cambiar(&self, estado: EstadoDeActualizacion) {
        *self.estado.lock().unwrap() = estado.clone();
        self.avisar(&estado);
    }

    fn avisar(&self, estado: &EstadoDeActualizacion) {
        for oyente in self.oyentes.lock().unwrap().iter() {
            oyente(estado);
        }
    }
}

pub mod en_la_app;

#[cfg(test)]
mod tests;
