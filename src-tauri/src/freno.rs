//! El freno de emergencia, como `src/core/brake/brake.ts`. Todo pedido a MIeL pasa por acá antes de
//! salir: si el freno está activado o el pedido pasaría un límite, no sale. Cuando salta, corta también
//! los pedidos que estaban en camino.
//!
//! | Qué detecta                                         | Qué hace                          |
//! | --------------------------------------------------- | --------------------------------- |
//! | Más de 2 inicios de sesión en una hora              | Se detiene                        |
//! | La misma página más de 3 veces en una vuelta        | Se detiene                        |
//! | Más de 40 pedidos en una vuelta o 300 en un día     | Se detiene hasta el día siguiente |
//! | Más de 500 descargas de la primera bajada en un día | Se detiene hasta el día siguiente |
//! | 3 errores seguidos (de red o 5xx)                   | Espera 5 minutos, después 15      |
//! | 5 errores seguidos, o MIeL responde 429 o 503       | Se detiene                        |
//! | El usuario toca "Detener todo"                      | Se detiene                        |
//!
//! La primera bajada del material de cada materia pasa una sola vez por cuatrimestre: lleva su propia
//! cuenta y no suma a la del día ni a la de la vuelta. Lo demás la frena igual.

use std::collections::HashMap;
use std::io;

use chrono::{DateTime, Duration, FixedOffset, Local, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::archivo_protegido::ArchivoProtegido;
use crate::panel::iso;

pub const INICIOS_POR_HORA: usize = 2;
pub const MISMA_PAGINA_POR_VUELTA: u32 = 3;
pub const POR_VUELTA: u32 = 40;
pub const POR_DIA: u32 = 300;
pub const PRIMERAS_BAJADAS_POR_DIA: u32 = 500;
/// Errores seguidos a partir de los cuales se espera antes de seguir.
const ESPERAR_DESDE: u32 = 3;
/// Espera según cuántos errores seguidos hubo: 3, 4, 5...
const MINUTOS_DE_ESPERA: [i64; 3] = [5, 15, 60];
const FRENAR_DESDE: u32 = 5;

pub const RUTA_DE_INGRESO: &str = "/principal/event/login/";

/// El estado del freno tal como lo ve la interfaz (`BrakeState` de `src/shared/brake.ts`). Las fechas
/// van como texto ISO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status")]
pub enum EstadoDelFreno {
    /// Se puede consultar MIeL.
    #[serde(rename = "running")]
    EnMarcha,
    /// Hubo errores seguidos: no sale ningún pedido hasta `hasta`.
    #[serde(rename = "cooling")]
    Esperando {
        motivo: String,
        #[serde(rename = "until")]
        hasta: String,
    },
    /// El freno saltó. Con `hasta` vuelve solo a esa hora (los límites diarios); sin `hasta` sigue
    /// detenido hasta que el usuario toque "Reanudar".
    #[serde(rename = "stopped")]
    Frenado {
        motivo: String,
        #[serde(rename = "since")]
        desde: String,
        #[serde(rename = "until")]
        hasta: Option<String>,
    },
}

/// Lo que el freno guarda para seguir igual aunque la app se cierre. Con los mismos nombres que
/// `BrakeData` de Electron.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatosDelFreno {
    #[serde(rename = "state")]
    pub estado: EstadoDelFreno,
    /// Día local (`aaaa-mm-dd`) al que corresponde `en_el_dia`.
    #[serde(rename = "day")]
    pub dia: String,
    #[serde(rename = "dayCount")]
    pub en_el_dia: u32,
    /// Descargas de la primera bajada del material en `dia`.
    #[serde(rename = "firstDownloads")]
    pub primeras_bajadas: u32,
    /// Inicios de sesión de la última hora.
    #[serde(rename = "logins")]
    pub inicios: Vec<String>,
    #[serde(rename = "errors")]
    pub errores: u32,
}

impl Default for DatosDelFreno {
    fn default() -> Self {
        DatosDelFreno {
            estado: EstadoDelFreno::EnMarcha,
            dia: String::new(),
            en_el_dia: 0,
            primeras_bajadas: 0,
            inicios: vec![],
            errores: 0,
        }
    }
}

impl DatosDelFreno {
    /// Lee lo guardado como `FileBrakeStore` de Electron: un archivo que no se entiende equivale a no
    /// tener nada guardado, y un conteo ilegible vale cero.
    fn desde_json(texto: &[u8]) -> Option<DatosDelFreno> {
        let datos: Value = serde_json::from_slice(texto).ok()?;
        let estado = serde_json::from_value(datos.get("state")?.clone()).ok()?;
        let inicios = datos.get("logins")?.as_array()?.iter().filter_map(|i| i.as_str().map(str::to_string)).collect();
        let cuenta = |campo: &str| datos.get(campo).and_then(Value::as_u64).map_or(0, |n| n as u32);
        Some(DatosDelFreno {
            estado,
            dia: datos.get("day").and_then(Value::as_str).unwrap_or("").to_string(),
            en_el_dia: cuenta("dayCount"),
            primeras_bajadas: cuenta("firstDownloads"),
            inicios,
            errores: cuenta("errors"),
        })
    }
}

/// Dónde guarda el freno su estado.
pub trait AlmacenDelFreno: Send {
    fn cargar(&self) -> Option<DatosDelFreno>;
    fn guardar(&self, datos: &DatosDelFreno) -> io::Result<()>;
}

/// En un archivo protegido aparte de la base: así sigue activado aunque la app se cierre y no se
/// borra al cerrar sesión.
impl AlmacenDelFreno for ArchivoProtegido {
    fn cargar(&self) -> Option<DatosDelFreno> {
        DatosDelFreno::desde_json(&self.leer()?)
    }

    fn guardar(&self, datos: &DatosDelFreno) -> io::Result<()> {
        self.escribir(&serde_json::to_vec(datos)?)
    }
}

/// Qué clase de pedido pide permiso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clase {
    /// Lo pide la sincronización: cuenta para los límites de la vuelta en curso y los del día.
    Vuelta,
    /// Lo pidió el usuario (por ejemplo, para entregar): no cuenta para la vuelta, sí para el día.
    Manual,
    /// Una descarga de la primera bajada del material de una materia: lleva su propia cuenta.
    PrimeraBajada,
}

/// Cómo le fue a un pedido que salió.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resultado {
    Estado(u16),
    /// No llegó respuesta: un error de red.
    Fallo,
}

/// El pedido no sale: el freno está activado o el pedido pasaría un límite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorDeFreno(pub String);

pub type Reloj = Box<dyn Fn() -> DateTime<Local> + Send>;
type Oyente = Box<dyn Fn(&EstadoDelFreno) + Send>;

struct Vuelta {
    cuenta: u32,
    paginas: HashMap<String, u32>,
}

pub struct Freno {
    almacen: Box<dyn AlmacenDelFreno>,
    reloj: Reloj,
    /// Se llama si no se puede guardar el estado. Sin guardar, un "Detener todo" no sobrevive a
    /// reiniciar la app: alguien tiene que enterarse.
    al_fallar_el_guardado: Box<dyn Fn(io::Error) + Send>,
    oyentes: Vec<Oyente>,
    datos: DatosDelFreno,
    corte: CancellationToken,
    vuelta: Option<Vuelta>,
    /// Hay conteos de la vuelta en curso sin guardar: se guardan todos juntos al terminarla.
    sin_guardar: bool,
}

impl Freno {
    pub fn abrir(almacen: Box<dyn AlmacenDelFreno>, reloj: Reloj, al_fallar_el_guardado: Box<dyn Fn(io::Error) + Send>) -> Freno {
        let datos = almacen.cargar().unwrap_or_default();
        let mut freno = Freno {
            almacen,
            reloj,
            al_fallar_el_guardado,
            oyentes: vec![],
            datos,
            corte: CancellationToken::new(),
            vuelta: None,
            sin_guardar: false,
        };
        freno.revisar_vencimiento();
        freno
    }

    pub fn estado(&mut self) -> EstadoDelFreno {
        self.revisar_vencimiento();
        self.datos.estado.clone()
    }

    pub fn al_cambiar(&mut self, oyente: impl Fn(&EstadoDelFreno) + Send + 'static) {
        self.oyentes.push(Box::new(oyente));
    }

    /// Pedidos que salieron hoy, sin los de la primera bajada del material.
    #[allow(dead_code)] // Lo usan las vueltas, que todavía no están en Rust.
    pub fn pedidos_de_hoy(&self) -> u32 {
        if self.datos.dia == dia_local((self.reloj)()) { self.datos.en_el_dia } else { 0 }
    }

    /// Pedidos que le quedan a la vuelta en curso antes de su límite.
    #[allow(dead_code)] // Lo usan las vueltas, que todavía no están en Rust.
    pub fn lugar_en_la_vuelta(&self) -> u32 {
        POR_VUELTA - self.vuelta.as_ref().map_or(0, |v| v.cuenta)
    }

    /// Se corta cuando el freno salta. Los pedidos en camino la escuchan.
    pub fn senal(&self) -> CancellationToken {
        self.corte.clone()
    }

    /// Se llama antes de cada pedido. Si no puede salir, es un error; si saldría pasando un límite,
    /// además activa el freno.
    pub fn admitir(&mut self, ruta: &str, clase: Clase) -> Result<(), ErrorDeFreno> {
        match self.estado() {
            EstadoDelFreno::Frenado { motivo, .. } => return Err(ErrorDeFreno(format!("Freno de emergencia activado: {motivo}"))),
            EstadoDelFreno::Esperando { motivo, .. } => return Err(ErrorDeFreno(motivo)),
            EstadoDelFreno::EnMarcha => {}
        }

        let ahora = (self.reloj)();
        let ruta = ruta.split('?').next().unwrap_or(ruta);
        let cuenta_para_la_vuelta = clase != Clase::Manual && self.vuelta.is_some();
        self.cambiar_de_dia(ahora);

        if clase == Clase::PrimeraBajada {
            if self.datos.primeras_bajadas >= PRIMERAS_BAJADAS_POR_DIA {
                let motivo = format!("Se llegó a {PRIMERAS_BAJADAS_POR_DIA} descargas de material en el día.");
                return self.negar(motivo, Some(inicio_del_dia_siguiente(ahora)));
            }
            self.datos.primeras_bajadas += 1;
            self.guardar();
            return Ok(());
        }
        if self.datos.en_el_dia >= POR_DIA {
            return self.negar(format!("Se llegó a {POR_DIA} peticiones en el día."), Some(inicio_del_dia_siguiente(ahora)));
        }
        if let Some(vuelta) = self.vuelta.as_ref().filter(|_| cuenta_para_la_vuelta) {
            if vuelta.cuenta >= POR_VUELTA {
                return self.negar(format!("Una vuelta pasó las {POR_VUELTA} peticiones."), Some(inicio_del_dia_siguiente(ahora)));
            }
            if vuelta.paginas.get(ruta).copied().unwrap_or(0) >= MISMA_PAGINA_POR_VUELTA {
                let motivo = format!("Se pidió la misma página más de {MISMA_PAGINA_POR_VUELTA} veces en una vuelta ({ruta}).");
                return self.negar(motivo, None);
            }
        }
        if ruta == RUTA_DE_INGRESO {
            self.datos.inicios.retain(|inicio| {
                DateTime::parse_from_rfc3339(inicio).is_ok_and(|cuando| ahora.signed_duration_since(cuando) < Duration::hours(1))
            });
            if self.datos.inicios.len() >= INICIOS_POR_HORA {
                return self.negar(format!("Hubo más de {INICIOS_POR_HORA} inicios de sesión en una hora."), None);
            }
            self.datos.inicios.push(iso(ahora.fixed_offset()));
        }

        self.datos.en_el_dia += 1;
        if let Some(vuelta) = self.vuelta.as_mut().filter(|_| cuenta_para_la_vuelta) {
            vuelta.cuenta += 1;
            *vuelta.paginas.entry(ruta.to_string()).or_insert(0) += 1;
        }
        // Dentro de una vuelta, los conteos se guardan al terminarla. Un inicio de sesión se guarda
        // enseguida: es el límite que cuida que no se bloquee la cuenta.
        if cuenta_para_la_vuelta && ruta != RUTA_DE_INGRESO {
            self.sin_guardar = true;
            return Ok(());
        }
        self.guardar();
        Ok(())
    }

    /// Se llama con el resultado de cada pedido que salió.
    pub fn registrar(&mut self, resultado: Resultado) {
        if let Resultado::Estado(estado @ (429 | 503)) = resultado {
            let razon = if estado == 429 { "demasiadas peticiones" } else { "servicio no disponible" };
            return self.frenar(format!("MIeL respondió {estado} ({razon})."), None);
        }

        // Solo cuentan los errores de red y los 5xx: un 404 (por ejemplo, de una comisión que ya no
        // existe) no dice que MIeL esté fallando.
        let fallo = matches!(resultado, Resultado::Fallo | Resultado::Estado(500..));
        if !fallo {
            if self.datos.errores != 0 {
                self.datos.errores = 0;
                self.guardar();
            }
            return;
        }

        self.datos.errores += 1;
        let errores = self.datos.errores;
        if errores >= FRENAR_DESDE {
            return self.frenar(format!("{errores} errores seguidos al hablar con MIeL."), None);
        }
        if errores >= ESPERAR_DESDE {
            let minutos = MINUTOS_DE_ESPERA.get((errores - ESPERAR_DESDE) as usize).copied().unwrap_or(60);
            let hasta = (self.reloj)() + Duration::minutes(minutos);
            return self.cambiar(EstadoDelFreno::Esperando {
                motivo: format!(
                    "Hubo {errores} errores seguidos al hablar con MIeL: se vuelve a intentar a las {}.",
                    hasta.format("%H:%M")
                ),
                hasta: iso(hasta.fixed_offset()),
            });
        }
        self.guardar();
    }

    /// Activa el freno: no sale ningún pedido más y se cortan los que estaban en camino.
    pub fn frenar(&mut self, motivo: String, hasta: Option<DateTime<Local>>) {
        let desde = iso((self.reloj)().fixed_offset());
        self.cambiar(EstadoDelFreno::Frenado { motivo, desde, hasta: hasta.map(|h| iso(h.fixed_offset())) });
    }

    /// "Reanudar": vuelve a dejar salir pedidos. Olvida los errores seguidos y los inicios de sesión
    /// de la última hora: si no, el próximo intento de entrar volvería a frenar enseguida.
    pub fn reanudar(&mut self) {
        self.datos.errores = 0;
        self.datos.inicios.clear();
        self.cambiar(EstadoDelFreno::EnMarcha);
    }

    /// Las vueltas de sincronización se cuentan aparte para los límites por vuelta.
    #[allow(dead_code)] // Lo usan las vueltas, que todavía no están en Rust.
    pub fn empezar_vuelta(&mut self) {
        self.vuelta = Some(Vuelta { cuenta: 0, paginas: HashMap::new() });
    }

    /// Termina la vuelta y guarda los conteos que quedaron pendientes.
    #[allow(dead_code)] // Lo usan las vueltas, que todavía no están en Rust.
    pub fn terminar_vuelta(&mut self) {
        self.vuelta = None;
        if self.sin_guardar {
            self.guardar();
        }
    }

    fn negar(&mut self, motivo: String, hasta: Option<DateTime<Local>>) -> Result<(), ErrorDeFreno> {
        self.frenar(motivo.clone(), hasta);
        Err(ErrorDeFreno(format!("Freno de emergencia activado: {motivo}")))
    }

    fn cambiar(&mut self, estado: EstadoDelFreno) {
        if estado != EstadoDelFreno::EnMarcha {
            // Lo que esté en camino se corta; los pedidos nuevos usan una señal nueva.
            self.corte.cancel();
            self.corte = CancellationToken::new();
        }
        self.datos.estado = estado;
        self.guardar();
        self.avisar();
    }

    /// Cuándo se levanta solo: la hora de fin de una espera o de un límite diario. `None` si está en
    /// marcha o detenido hasta que el usuario toque "Reanudar". El freno se levanta al consultarlo: quien
    /// arma la app lo consulta a esa hora, para avisarle a la ventana (como `scheduleExpiry` en Electron).
    pub fn vence_el(&self) -> Option<DateTime<FixedOffset>> {
        match &self.datos.estado {
            EstadoDelFreno::Esperando { hasta, .. } | EstadoDelFreno::Frenado { hasta: Some(hasta), .. } => {
                DateTime::parse_from_rfc3339(hasta).ok()
            }
            _ => None,
        }
    }

    /// Un freno con hora de fin (límite diario o espera por errores) se levanta solo.
    fn revisar_vencimiento(&mut self) {
        let hasta = match &self.datos.estado {
            EstadoDelFreno::Esperando { hasta, .. } | EstadoDelFreno::Frenado { hasta: Some(hasta), .. } => hasta,
            _ => return,
        };
        let vencido = DateTime::parse_from_rfc3339(hasta).map_or(true, |hasta| (self.reloj)() >= hasta);
        if !vencido {
            return;
        }
        self.datos.estado = EstadoDelFreno::EnMarcha;
        self.guardar();
        self.avisar();
    }

    fn cambiar_de_dia(&mut self, ahora: DateTime<Local>) {
        let dia = dia_local(ahora);
        if self.datos.dia != dia {
            self.datos.dia = dia;
            self.datos.en_el_dia = 0;
            self.datos.primeras_bajadas = 0;
        }
    }

    fn guardar(&mut self) {
        self.sin_guardar = false;
        if let Err(err) = self.almacen.guardar(&self.datos) {
            (self.al_fallar_el_guardado)(err);
        }
    }

    fn avisar(&self) {
        for oyente in &self.oyentes {
            oyente(&self.datos.estado);
        }
    }
}

fn dia_local(fecha: DateTime<Local>) -> String {
    fecha.format("%Y-%m-%d").to_string()
}

fn inicio_del_dia_siguiente(fecha: DateTime<Local>) -> DateTime<Local> {
    let manana = fecha.date_naive().succ_opt().unwrap().and_time(NaiveTime::MIN);
    Local.from_local_datetime(&manana).earliest().unwrap_or(fecha + Duration::days(1))
}

#[cfg(test)]
mod tests;
