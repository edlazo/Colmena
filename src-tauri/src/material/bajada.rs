//! Cuándo se baja el material, como `MaterialSync` (`src/core/material/material-sync.ts`). La primera bajada de
//! cada materia va aparte de las vueltas y se hace de una vez; después, lo nuevo y lo que cambió se baja dentro de
//! cada vuelta, con lo que sobra del día. "Bajar ahora" baja en el momento, como pedido del usuario.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::bajador::{ArchivoPendiente, Bajador, CorteDeLaBajada, ErrorDeLaCarpeta, PaginasDelMaterial};
use crate::base::ErrorDeBase;
use crate::sesion_frenada::ErrorDePedido;
use crate::vuelta::{Azar, Esperar};

/// Archivos nuevos o cambiados que se bajan como mucho en una vuelta.
pub const MAX_NUEVOS_POR_VUELTA: u32 = 5;

/// Con el día por encima de esto no se bajan archivos nuevos: lo que queda es para las vueltas.
pub const PRESUPUESTO_DEL_DIA: u32 = 250;

/// Entre un archivo y el siguiente, igual que entre páginas, en milisegundos.
const ESPERA_ENTRE_ARCHIVOS: (f64, f64) = (3_000.0, 15_000.0);

/// Cada cuánto se fija si terminó la vuelta, cuando la primera bajada le cede el paso.
pub const MIRAR_LA_VUELTA: Duration = Duration::from_secs(2);

/// Lo que la bajada necesita saber y avisar de afuera.
pub struct AlrededorDeLaBajada {
    /// Si hay una vuelta de sincronización corriendo: la primera bajada la espera.
    pub vuelta_corriendo: Box<dyn Fn() -> bool + Send + Sync>,
    /// Pedidos que ya salieron hoy, para el presupuesto de lo nuevo.
    pub pedidos_de_hoy: Box<dyn Fn() -> u32 + Send + Sync>,
    /// Pedidos que le quedan a la vuelta en curso: pasarse activa el freno hasta el día siguiente.
    pub lugar_en_la_vuelta: Box<dyn Fn() -> u32 + Send + Sync>,
    /// Cada vez que cambia el estado de un archivo.
    pub al_cambiar: Box<dyn Fn() + Send + Sync>,
    /// Las materias que terminan su primera bajada, para avisar "Material cargado".
    pub al_cargar: Box<dyn Fn(Vec<String>) + Send + Sync>,
    pub esperar: Esperar,
    pub azar: Mutex<Azar>,
}

/// Por qué terminó antes la primera bajada.
#[derive(Debug)]
enum Fin {
    Corte(CorteDeLaBajada),
    Carpeta(ErrorDeLaCarpeta),
}

impl fmt::Display for Fin {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fin::Corte(err) => write!(f, "{err}"),
            Fin::Carpeta(err) => write!(f, "{err}"),
        }
    }
}

impl From<CorteDeLaBajada> for Fin {
    fn from(err: CorteDeLaBajada) -> Self {
        Fin::Corte(err)
    }
}

impl From<ErrorDeBase> for Fin {
    fn from(err: ErrorDeBase) -> Self {
        Fin::Corte(err.into())
    }
}

impl From<ErrorDeLaCarpeta> for Fin {
    fn from(err: ErrorDeLaCarpeta) -> Self {
        Fin::Carpeta(err)
    }
}

pub struct BajadaDelMaterial<P> {
    bajador: Bajador<P>,
    alrededor: AlrededorDeLaBajada,
    /// Corta la primera bajada y "Bajar ahora". Al cortar se cambia por una nueva: lo que arranque después no
    /// nace cortado.
    cancelar: Mutex<CancellationToken>,
    /// La primera bajada en curso: cambia a `true` cuando termina o se corta.
    primera: Mutex<Option<watch::Receiver<bool>>>,
    /// El archivo que se está bajando, para mostrarlo como "bajando".
    bajando: Mutex<Option<(String, String)>>,
    /// Las bajadas van de a una: dos a la vez pisarían el mismo archivo y lo que muestra `bajando`.
    turno: tokio::sync::Mutex<()>,
}

impl<P: PaginasDelMaterial> BajadaDelMaterial<P> {
    pub fn new(bajador: Bajador<P>, alrededor: AlrededorDeLaBajada) -> BajadaDelMaterial<P> {
        BajadaDelMaterial {
            bajador,
            alrededor,
            cancelar: Mutex::default(),
            primera: Mutex::default(),
            bajando: Mutex::default(),
            turno: tokio::sync::Mutex::default(),
        }
    }

    /// El archivo que se está bajando: la comisión y el número.
    pub fn bajando(&self) -> Option<(String, String)> {
        self.bajando.lock().unwrap().clone()
    }

    /// Dentro de una vuelta, después de leer las páginas: lo nuevo y lo que cambió, si sobra en el día. Un archivo
    /// que no se pudo bajar se reintenta en otra vuelta.
    pub async fn bajar_lo_nuevo(&self, cancelar: &CancellationToken) {
        let a = &self.alrededor;
        let lugar = MAX_NUEVOS_POR_VUELTA.min(PRESUPUESTO_DEL_DIA.saturating_sub((a.pedidos_de_hoy)())).min((a.lugar_en_la_vuelta)());
        let pendientes = match self.bajador.pendientes(false, i64::from(lugar)) {
            Ok(pendientes) => pendientes,
            Err(err) => return eprintln!("No se pudo ver qué material falta bajar: {err}"),
        };
        for archivo in pendientes {
            if self.pausa(cancelar).await.is_err() || self.traer(&archivo, cancelar, false).await.is_err() {
                return;
            }
        }
    }

    /// Al terminar una vuelta: arranca la primera bajada de las materias que la necesiten, si no está corriendo.
    /// No hace falta esperarla; lo que devuelve termina cuando ella termina o se corta.
    pub fn despues_de_la_vuelta(self: &Arc<Self>) -> impl Future<Output = ()> + Send + 'static {
        let mut primera = self.primera.lock().unwrap();
        let mut termino = match primera.as_ref().filter(|termino| !*termino.borrow()) {
            Some(termino) => termino.clone(),
            None => {
                let (avisar, termino) = watch::channel(false);
                let bajada = Arc::clone(self);
                let cancelar = self.cancelar.lock().unwrap().clone();
                tokio::spawn(async move {
                    bajada.la_primera(&cancelar).await;
                    let _ = avisar.send(true);
                });
                *primera = Some(termino.clone());
                termino
            }
        };
        async move {
            let _ = termino.wait_for(|termino| *termino).await;
        }
    }

    /// "Bajar ahora". No hace nada si el archivo ya está al día o no es un archivo.
    pub async fn bajar_ahora(&self, comision_id: &str, id: &str) -> Result<(), CorteDeLaBajada> {
        let Some(archivo) = self.bajador.uno(comision_id, id)? else { return Ok(()) };
        let cancelar = self.cancelar.lock().unwrap().clone();
        self.traer(&archivo, &cancelar, true).await.map(|_| ())
    }

    /// Corta la bajada en curso sin esperarla.
    pub fn cortar(&self) {
        let mut cancelar = self.cancelar.lock().unwrap();
        cancelar.cancel();
        *cancelar = CancellationToken::new();
    }

    /// Corta la bajada en curso y espera a que termine.
    pub async fn detener(&self) {
        self.cortar();
        let termino = self.primera.lock().unwrap().clone();
        if let Some(mut termino) = termino {
            let _ = termino.wait_for(|termino| *termino).await;
        }
    }

    /// Al cerrar sesión, después de cortar: borra todo el material de la PC. No espera el archivo en camino: lo que
    /// llegue después del corte ya no se guarda.
    pub fn borrar_lo_bajado(&self) {
        if let Err(err) = self.bajador.borrar_todo() {
            eprintln!("No se pudo borrar el material: {err}");
        }
    }

    async fn la_primera(&self, cancelar: &CancellationToken) {
        let resultado: Result<(), Fin> = async {
            while let Some(archivo) = self.bajador.pendientes(true, 1)?.pop() {
                // La vuelta va primero: la bajada sigue cuando termina.
                while (self.alrededor.vuelta_corriendo)() {
                    self.esperar(MIRAR_LA_VUELTA, cancelar).await?;
                }
                self.pausa(cancelar).await?;
                self.traer(&archivo, cancelar, false).await?;
                // Cada materia se da por cargada apenas termina su último archivo, no al final de todas.
                self.terminar_la_primera()?;
            }
            self.terminar_la_primera()?;
            self.bajador.limpiar()?;
            Ok(())
        }
        .await;
        // Un corte o el freno dejan la bajada a medias: sigue después de la próxima vuelta.
        let frenada = matches!(&resultado, Err(Fin::Corte(CorteDeLaBajada::Miel(err))) if err.es_del_freno());
        if let Err(err) = resultado {
            if !cancelar.is_cancelled() && !frenada {
                eprintln!("No se pudo bajar el material: {err}");
            }
        }
        (self.alrededor.al_cambiar)();
    }

    fn terminar_la_primera(&self) -> Result<(), ErrorDeBase> {
        let listas = self.bajador.terminar_la_primera()?;
        if !listas.is_empty() {
            (self.alrededor.al_cargar)(listas);
        }
        Ok(())
    }

    async fn traer(&self, archivo: &ArchivoPendiente, cancelar: &CancellationToken, manual: bool) -> Result<bool, CorteDeLaBajada> {
        let _turno = self.turno.lock().await;
        // Mientras esperaba su turno, otra bajada pudo haberlo traído.
        if self.bajador.uno(&archivo.comision_id, &archivo.id)?.is_none() {
            return Ok(false);
        }
        *self.bajando.lock().unwrap() = Some((archivo.comision_id.clone(), archivo.id.clone()));
        (self.alrededor.al_cambiar)();
        let bajado = self.bajador.bajar(archivo, cancelar, manual).await;
        *self.bajando.lock().unwrap() = None;
        (self.alrededor.al_cambiar)();
        bajado
    }

    async fn pausa(&self, cancelar: &CancellationToken) -> Result<(), CorteDeLaBajada> {
        let (minimo, maximo) = ESPERA_ENTRE_ARCHIVOS;
        let azar = (&mut *self.alrededor.azar.lock().unwrap())();
        self.esperar(Duration::from_secs_f64((minimo + azar * (maximo - minimo)) / 1000.0), cancelar).await
    }

    async fn esperar(&self, espera: Duration, cancelar: &CancellationToken) -> Result<(), CorteDeLaBajada> {
        tokio::select! {
            biased;
            _ = cancelar.cancelled() => Err(CorteDeLaBajada::Miel(ErrorDePedido::Cancelado.into())),
            _ = (self.alrededor.esperar)(espera) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
