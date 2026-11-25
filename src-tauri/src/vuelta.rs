//! Una vuelta de sincronización, como `SyncRound` (`src/core/sync/round.ts`): lee la página principal y,
//! de cada materia seguida, solo las secciones cuyo contador cambió; abre de a poco los mensajes, temas y
//! prácticas que hacen falta, y guarda todo. Si una sección falla, sigue con las demás.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration as Espera;

use chrono::{DateTime, Duration, FixedOffset, Local};
use tokio_util::sync::CancellationToken;

use crate::base::{ErrorDeBase, Reloj};
use crate::cliente::{ErrorDeLectura, PaginaPrincipal, PaginasDeMiel};
use crate::guardado::{ComisionGuardada, Guardado};
use crate::paginas::SinLeer;

/// "Unas pocas veces por día": con vueltas de 07:00 a 23:00 da unas cuatro revisiones.
const REVISION_COMPLETA_CADA: Duration = Duration::hours(4);

/// Entre una página y la siguiente, en milisegundos.
const ESPERA_ENTRE_PAGINAS: (f64, f64) = (3_000.0, 15_000.0);

/// Mensajes, temas y prácticas que se abren como mucho en una vuelta. Los que queden se abren en las
/// siguientes; así una vuelta nunca se acerca al límite de 40 pedidos del freno.
pub const ABRIR_POR_VUELTA: i64 = 10;

/// De lo previo (lo que ya estaba en la primera lectura) se abre como mucho esto por vuelta, después de lo
/// nuevo y dentro del mismo tope, solo para buscar plazos.
pub const PREVIO_POR_VUELTA: i64 = 4;

/// Veces que se intenta abrir un mismo mensaje o tema mientras la app está abierta. Uno que falla siempre
/// (formato distinto, borrado en MIeL) no puede pedirse en todas las vueltas.
pub const INTENTOS_POR_PAGINA: u32 = 3;

/// Lo que dejó una vuelta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resumen {
    /// Páginas pedidas a MIeL en la vuelta.
    pub paginas: i64,
    /// Mensajes, temas, prácticas y eventos nuevos o con cambios.
    pub novedades: i64,
    /// Si la vuelta incluyó la revisión de prácticas y calendario.
    pub completa: bool,
}

#[derive(Debug)]
pub enum ErrorDeVuelta {
    /// Se cortó la vuelta: la sincronización se detuvo o se cerró la sesión.
    Cortada,
    /// No hay una sesión iniciada para hacer la vuelta.
    SinSesion,
    /// No se pudo leer la página principal, o el freno frenó la vuelta.
    Lectura(ErrorDeLectura),
    Guardado(ErrorDeBase),
    /// La vuelta terminó pero no pudo leer algunas secciones. Lo demás quedó guardado; las que fallaron se
    /// vuelven a intentar en las vueltas siguientes.
    Incompleta {
        fallidas: Vec<String>,
        #[allow(dead_code)] // Lo miran los tests; el ciclo solo usa el motivo, como en Electron.
        resumen: Resumen,
    },
}

impl fmt::Display for ErrorDeVuelta {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ErrorDeVuelta::Cortada => write!(f, "Se cortó la vuelta"),
            ErrorDeVuelta::SinSesion => write!(f, "No hay una sesión iniciada en MIeL"),
            ErrorDeVuelta::Lectura(err) => write!(f, "{}", err.mensaje()),
            ErrorDeVuelta::Guardado(err) => write!(f, "{err}"),
            ErrorDeVuelta::Incompleta { fallidas, .. } if fallidas.len() == 1 => {
                write!(f, "No se pudo leer una sección: {}", fallidas[0])
            }
            ErrorDeVuelta::Incompleta { fallidas, .. } => {
                write!(f, "No se pudieron leer {} secciones: {}", fallidas.len(), fallidas.join("; "))
            }
        }
    }
}

impl From<ErrorDeBase> for ErrorDeVuelta {
    fn from(err: ErrorDeBase) -> Self {
        ErrorDeVuelta::Guardado(err)
    }
}

/// Una espera que se puede cortar: la de entre páginas.
pub type Esperar = Box<dyn Fn(Espera) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;
pub type Azar = Box<dyn FnMut() -> f64 + Send + Sync>;

/// Un número al azar entre 0 y 1, como `Math.random()`.
pub fn azar() -> Azar {
    use aes_gcm::aead::rand_core::RngCore;
    Box::new(|| (aes_gcm::aead::OsRng.next_u64() >> 11) as f64 / (1u64 << 53) as f64)
}

/// Qué hay que pedir: una sección de una materia, el calendario, o algo que se abre.
#[derive(Clone)]
enum Que {
    Bandeja(i64),
    Foro(i64),
    Practicas,
    Material,
    Calendario,
    Mensaje(String),
    Tema(String),
    Practica(String),
}

/// Una página que se pide y se guarda.
#[derive(Clone)]
struct Paso {
    /// `None` para el calendario.
    comision: Option<ComisionGuardada>,
    que: Que,
}

impl Paso {
    /// Para informar cuál falló, por ejemplo "foro de Álgebra".
    fn etiqueta(&self) -> String {
        let nombre = self.comision.as_ref().map_or("", |c| c.nombre.as_str());
        match &self.que {
            Que::Bandeja(_) => format!("mensajes de {nombre}"),
            Que::Foro(_) => format!("foro de {nombre}"),
            Que::Practicas => format!("prácticas de {nombre}"),
            Que::Material => format!("material de {nombre}"),
            Que::Calendario => "calendario".to_string(),
            Que::Mensaje(id) => format!("mensaje {id} de {nombre}"),
            Que::Tema(id) => format!("tema {id} de {nombre}"),
            Que::Practica(id) => format!("práctica {id} de {nombre}"),
        }
    }

    /// La clave con que se cuentan los intentos fallidos de abrirlo; `None` si no es algo que se abre.
    fn clave_de_intentos(&self) -> Option<String> {
        let comision = self.comision.as_ref().map_or("", |c| c.id.as_str());
        match &self.que {
            Que::Mensaje(id) => Some(format!("mensaje:{id}")),
            Que::Tema(id) => Some(format!("tema:{id}")),
            Que::Practica(id) => Some(format!("practica:{comision}/{id}")),
            _ => None,
        }
    }
}

pub struct Vuelta {
    guardado: Guardado,
    reloj: Reloj,
    esperar: Esperar,
    azar: Azar,
    /// Intentos fallidos de abrir cada mensaje (`mensaje:<id>`), tema (`tema:<id>`) o práctica
    /// (`practica:<comisión>/<id>`), mientras la app sigue abierta.
    intentos_fallidos: HashMap<String, u32>,
    /// Comisiones cuya lista de prácticas se lee en esta vuelta aunque no toque la revisión completa: las de
    /// entregas sin confirmar, para buscarlas cuanto antes.
    practicas_a_leer: Box<dyn Fn() -> Vec<String> + Send + Sync>,
}

/// Lo que queda por abrir en la vuelta en curso.
struct Topes {
    abrir: i64,
    previo: i64,
}

impl Vuelta {
    pub fn new(guardado: Guardado, reloj: Reloj, esperar: Esperar, azar: Azar) -> Vuelta {
        Vuelta { guardado, reloj, esperar, azar, intentos_fallidos: HashMap::new(), practicas_a_leer: Box::new(Vec::new) }
    }

    /// Lee también la lista de prácticas de las comisiones que dice `practicas_a_leer` (`practicasDue`).
    pub fn con_practicas_a_leer(&mut self, practicas_a_leer: impl Fn() -> Vec<String> + Send + Sync + 'static) {
        self.practicas_a_leer = Box::new(practicas_a_leer);
    }

    /// Corre una vuelta. `recuperar_la_sesion` intenta volver a entrar si la página principal no llega, y
    /// devuelve si quedó adentro. Si alguna sección falla, sigue con las demás y al final devuelve
    /// `Incompleta` con las que no se pudieron leer.
    pub async fn correr(
        &mut self,
        paginas: &mut impl PaginasDeMiel,
        recuperar_la_sesion: impl AsyncFnOnce() -> bool,
        cancelar: &CancellationToken,
    ) -> Result<Resumen, ErrorDeVuelta> {
        let principal = leer_la_principal(paginas, recuperar_la_sesion, cancelar).await?;
        // Si se cerró la sesión mientras la página venía en camino, no se guarda nada: la base ya puede estar
        // vacía y lista para otra cuenta. Lo mismo vale antes de cada guardado.
        cortada(cancelar)?;
        self.guardado.guardar_comisiones(&principal.comisiones, principal.nombre.as_deref())?;
        let contadores: HashMap<&str, &SinLeer> = principal.comisiones.iter().map(|c| (c.id.as_str(), &c.sin_leer)).collect();

        let ahora = (self.reloj)();
        let completa = self.guardado.ultima_revision_completa().is_none_or(|ultima| ahora - ultima >= REVISION_COMPLETA_CADA);
        let practicas_a_leer = (self.practicas_a_leer)();
        let hoy = dia_local(ahora);

        // Abrir un mensaje o un tema lo marca como leído en MIeL. Lo que ya estaba en la primera lectura
        // también se abre, de a poco y después de lo nuevo, para buscar plazos: no es novedad.
        let mut topes = Topes { abrir: ABRIR_POR_VUELTA, previo: PREVIO_POR_VUELTA };
        let mut pasos = VecDeque::new();
        let mut comisiones = self.guardado.comisiones()?;
        mezclar(&mut comisiones, &mut self.azar);
        for comision in comisiones {
            let Some(sin_leer) = contadores.get(comision.id.as_str()).filter(|_| comision.seguida) else { continue };
            let paso = |que| Paso { comision: Some(comision.clone()), que };

            if comision.mensajes_sin_leer != Some(sin_leer.mensajes) {
                pasos.push_back(paso(Que::Bandeja(sin_leer.mensajes)));
            } else {
                // Mensajes que quedaron sin abrir en una vuelta anterior.
                pasos.extend(self.a_abrir(&comision, Que::Mensaje(String::new()), &mut topes)?);
            }
            if comision.foro_sin_leer != Some(sin_leer.foro) {
                pasos.push_back(paso(Que::Foro(sin_leer.foro)));
            } else {
                pasos.extend(self.a_abrir(&comision, Que::Tema(String::new()), &mut topes)?);
            }
            if completa || comision.practicas_leidas_el.is_none() || practicas_a_leer.contains(&comision.id) {
                pasos.push_back(paso(Que::Practicas));
            } else {
                pasos.extend(self.a_abrir(&comision, Que::Practica(String::new()), &mut topes)?);
            }
            let leido_hoy = comision
                .material_leido_el
                .as_deref()
                .and_then(|leido| DateTime::parse_from_rfc3339(leido).ok())
                .is_some_and(|leido| dia_local(leido) == hoy);
            if !leido_hoy {
                pasos.push_back(paso(Que::Material));
            }
        }
        if completa {
            pasos.push_back(Paso { comision: None, que: Que::Calendario });
        }

        let mut resumen = Resumen { paginas: 1, novedades: 0, completa };
        let mut fallidas = vec![];
        while let Some(paso) = pasos.pop_front() {
            let (minimo, maximo) = ESPERA_ENTRE_PAGINAS;
            let espera = Espera::from_secs_f64((minimo + (self.azar)() * (maximo - minimo)) / 1000.0);
            tokio::select! {
                biased;
                _ = cancelar.cancelled() => return Err(ErrorDeVuelta::Cortada),
                _ = (self.esperar)(espera) => {}
            }
            resumen.paginas += 1;
            match self.pedir_y_guardar(paginas, &paso, cancelar).await {
                Ok(novedades) => {
                    resumen.novedades += novedades;
                    // Lo que se abre a partir de esta página va enseguida, como haría una persona. Si no se puede
                    // calcular, esa sección cuenta como fallida y la vuelta sigue, como en Electron.
                    match self.despues_de(&paso, &mut topes) {
                        Ok(siguientes) => siguientes.into_iter().rev().for_each(|siguiente| pasos.push_front(siguiente)),
                        Err(err) => fallidas.push(format!("{} ({})", paso.etiqueta(), ErrorDeVuelta::Guardado(err))),
                    }
                }
                Err(err) => {
                    // Un corte o el freno de emergencia frenan toda la vuelta; cualquier otro error afecta solo a
                    // esa sección.
                    let del_freno = matches!(&err, ErrorDeVuelta::Lectura(lectura) if lectura.es_del_freno());
                    if cancelar.is_cancelled() || matches!(err, ErrorDeVuelta::Cortada) || del_freno {
                        return Err(if cancelar.is_cancelled() { ErrorDeVuelta::Cortada } else { err });
                    }
                    if let Some(clave) = paso.clave_de_intentos() {
                        *self.intentos_fallidos.entry(clave).or_insert(0) += 1;
                    }
                    fallidas.push(format!("{} ({err})", paso.etiqueta()));
                }
            }
        }

        cortada(cancelar)?;
        // La revisión completa se anota aunque falle alguna sección: si no, las prácticas y el calendario de
        // todas las materias se volverían a pedir en cada vuelta.
        if completa {
            self.guardado.anotar_revision_completa((self.reloj)())?;
        }
        if fallidas.is_empty() { Ok(resumen) } else { Err(ErrorDeVuelta::Incompleta { fallidas, resumen }) }
    }

    async fn pedir_y_guardar(
        &self,
        paginas: &mut impl PaginasDeMiel,
        paso: &Paso,
        cancelar: &CancellationToken,
    ) -> Result<i64, ErrorDeVuelta> {
        let g = &self.guardado;
        let lectura = ErrorDeVuelta::Lectura;
        let id = paso.comision.as_ref().map_or("", |c| c.id.as_str());
        Ok(match &paso.que {
            Que::Bandeja(sin_leer) => {
                let bandeja = paginas.bandeja(id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_bandeja(id, &bandeja.mensajes, *sin_leer)?
            }
            Que::Foro(sin_leer) => {
                let temas = paginas.temas(id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_temas(id, &temas, *sin_leer)?
            }
            Que::Practicas => {
                let practicas = paginas.practicas(id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_practicas(id, &practicas)?
            }
            Que::Material => {
                let carpetas = paginas.material(id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_material(id, &carpetas)?
            }
            Que::Calendario => {
                let eventos = paginas.calendario(cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_eventos(&eventos)?
            }
            Que::Mensaje(mensaje_id) => {
                let mensaje = paginas.mensaje(id, mensaje_id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_mensaje(id, &mensaje)?
            }
            Que::Tema(tema_id) => {
                let publicaciones = paginas.tema(id, tema_id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_publicaciones(id, tema_id, &publicaciones)?
            }
            Que::Practica(practica_id) => {
                let historial = paginas.practica(id, practica_id, cancelar).await.map_err(lectura)?;
                cortada(cancelar)?;
                g.guardar_practica(id, practica_id, &historial)?
            }
        })
    }

    /// Lo que hay que abrir después de leer una sección: los mensajes nuevos de la bandeja, los temas con
    /// mensajes nuevos o el detalle de las prácticas que cambiaron.
    fn despues_de(&self, paso: &Paso, topes: &mut Topes) -> Result<Vec<Paso>, ErrorDeBase> {
        let Some(comision) = &paso.comision else { return Ok(vec![]) };
        match paso.que {
            Que::Bandeja(_) => self.a_abrir(comision, Que::Mensaje(String::new()), topes),
            Que::Foro(_) => self.a_abrir(comision, Que::Tema(String::new()), topes),
            Que::Practicas => self.a_abrir(comision, Que::Practica(String::new()), topes),
            _ => Ok(vec![]),
        }
    }

    /// Lo que se abre de una sección (`que` dice cuál), dentro de los topes de la vuelta: primero lo nuevo y
    /// después lo previo, sin lo que ya falló demasiadas veces.
    fn a_abrir(&self, comision: &ComisionGuardada, que: Que, topes: &mut Topes) -> Result<Vec<Paso>, ErrorDeBase> {
        let g = &self.guardado;
        let saltear = self.abandonados(comision, &que);
        let pendientes = |limite: i64, saltear: &[String], previo: bool| match que {
            Que::Mensaje(_) => g.mensajes_pendientes(&comision.id, limite, saltear, previo),
            Que::Tema(_) => g.temas_pendientes(&comision.id, limite, saltear, previo),
            _ => g.practicas_pendientes(&comision.id, limite, saltear, previo),
        };
        let nuevos = pendientes(topes.abrir, &saltear, false)?;
        let saltear_con_nuevos: Vec<String> = saltear.iter().chain(&nuevos).cloned().collect();
        let viejos = pendientes((topes.abrir - nuevos.len() as i64).min(topes.previo), &saltear_con_nuevos, true)?;
        topes.abrir -= (nuevos.len() + viejos.len()) as i64;
        topes.previo -= viejos.len() as i64;
        Ok(nuevos
            .into_iter()
            .chain(viejos)
            .map(|id| {
                let que = match que {
                    Que::Mensaje(_) => Que::Mensaje(id),
                    Que::Tema(_) => Que::Tema(id),
                    _ => Que::Practica(id),
                };
                Paso { comision: Some(comision.clone()), que }
            })
            .collect())
    }

    /// Lo que ya falló `INTENTOS_POR_PAGINA` veces y no se vuelve a pedir mientras la app siga abierta.
    fn abandonados(&self, comision: &ComisionGuardada, que: &Que) -> Vec<String> {
        let prefijo = match que {
            Que::Mensaje(_) => "mensaje:".to_string(),
            Que::Tema(_) => "tema:".to_string(),
            _ => format!("practica:{}/", comision.id),
        };
        self.intentos_fallidos
            .iter()
            .filter(|(clave, intentos)| clave.starts_with(&prefijo) && **intentos >= INTENTOS_POR_PAGINA)
            .map(|(clave, _)| clave[prefijo.len()..].to_string())
            .collect()
    }
}

/// La sesión de MIeL vence sola de un día para el otro. Si la página principal no llega, se intenta
/// recuperar la sesión una vez y se vuelve a pedir, como `readAgainIfExpired`.
async fn leer_la_principal(
    paginas: &mut impl PaginasDeMiel,
    recuperar_la_sesion: impl AsyncFnOnce() -> bool,
    cancelar: &CancellationToken,
) -> Result<PaginaPrincipal, ErrorDeVuelta> {
    let err = match paginas.pagina_principal(cancelar).await {
        Ok(principal) => return Ok(principal),
        Err(err) => err,
    };
    cortada(cancelar)?;
    if !err.puede_ser_la_sesion_vencida() || !recuperar_la_sesion().await {
        return Err(ErrorDeVuelta::Lectura(err));
    }
    paginas.pagina_principal(cancelar).await.map_err(ErrorDeVuelta::Lectura)
}

fn cortada(cancelar: &CancellationToken) -> Result<(), ErrorDeVuelta> {
    if cancelar.is_cancelled() { Err(ErrorDeVuelta::Cortada) } else { Ok(()) }
}

fn dia_local(momento: DateTime<FixedOffset>) -> String {
    momento.with_timezone(&Local).format("%Y-%m-%d").to_string()
}

/// Mezcla las materias para recorrerlas en otro orden en cada vuelta, como `shuffle` de Electron.
fn mezclar<T>(lista: &mut [T], azar: &mut Azar) {
    for i in (1..lista.len()).rev() {
        let j = ((azar() * (i + 1) as f64).floor() as usize).min(i);
        lista.swap(i, j);
    }
}

#[cfg(test)]
mod tests;
