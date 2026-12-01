//! Lleva los recordatorios al calendario "Colmena" de Google, como `CalendarSync` (`src/core/calendar/calendar-sync.ts`):
//! un evento por entrega confirmada (o vencida), que se actualiza si cambia y se borra cuando ya no va (se entregó,
//! se descartó o se borró). Lo que ya está igual en Google no se vuelve a mandar.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{NaiveDateTime, TimeDelta};
use rusqlite::params;

use super::api::{Alarma, Alarmas, ApiDeCalendar, EventoDeCalendario, Momento};
use super::google::ErrorDeGoogle;
use crate::avisos::planificador::AVISOS_ANTES;
use crate::base::Base;

/// El nombre del calendario que crea Colmena en la cuenta de Google.
pub const NOMBRE_DEL_CALENDARIO: &str = "Colmena";

/// Los eventos empiezan media hora antes de la entrega y terminan justo a esa hora: en el calendario se ve hasta
/// cuándo hay tiempo. Las alarmas se corren lo mismo para caer a 3 días, 1 día y 3 horas de la entrega, como los
/// avisos de Windows.
const ANTICIPO_EN_MINUTOS: i64 = 30;

/// Lo que va a Google de un recordatorio. `vence` es `aaaa-mm-ddThh:mm` en hora local. Las notas no van: lo que la
/// persona escribe en la app queda en la PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntregaEnCalendario {
    pub titulo: String,
    pub vence: String,
    pub materia: Option<String>,
    pub formato: Option<String>,
}

/// El id del evento en Google sale del recordatorio: crearlo dos veces (por ejemplo, si la app se cerró antes de
/// anotarlo) no lo duplica. Google pide letras de la a a la v y números.
pub fn id_del_evento(recordatorio_id: i64) -> String {
    format!("colmena{recordatorio_id}")
}

/// `aaaa-mm-ddThh:mm` en hora local, corrido `minutos` minutos, como `aaaa-mm-ddThh:mm:00`.
fn correr(vence: &str, minutos: i64) -> String {
    match NaiveDateTime::parse_from_str(vence, "%Y-%m-%dT%H:%M") {
        Ok(momento) => (momento + TimeDelta::minutes(minutos)).format("%Y-%m-%dT%H:%M:00").to_string(),
        Err(_) => format!("{vence}:00"),
    }
}

/// El evento de una entrega: termina a la hora en que vence y avisa a 3 días, 1 día y 3 horas.
pub fn evento_de(entrega: &EntregaEnCalendario, zona: &str) -> EventoDeCalendario {
    let mut descripcion: Vec<String> = vec![];
    descripcion.extend(entrega.materia.clone().filter(|m| !m.is_empty()));
    descripcion.extend(entrega.formato.as_ref().filter(|f| !f.is_empty()).map(|f| format!("Formato: {f}")));
    descripcion.push("Lo mantiene Colmena: para cambiarlo, editá el recordatorio en la app.".into());
    let momento = |minutos| Momento { date_time: correr(&entrega.vence, minutos), time_zone: zona.to_string() };
    let overrides = AVISOS_ANTES
        .iter()
        .rev()
        .map(|(_, antes)| Alarma { method: "popup", minutes: antes / 60_000 + ANTICIPO_EN_MINUTOS })
        .collect();
    EventoDeCalendario {
        summary: entrega.titulo.clone(),
        description: descripcion.join("\n"),
        start: momento(-ANTICIPO_EN_MINUTOS),
        end: momento(0),
        reminders: Alarmas { use_default: false, overrides },
        status: "confirmed",
    }
}

/// Dónde queda el id del calendario "Colmena": junto al permiso de Google, no en la base. Así, si se borra la base
/// (cerrar sesión, entrar con otro usuario), igual se sabe qué calendario borrar.
pub trait IdDelCalendario: Send + Sync {
    fn leer(&self) -> Option<String>;
    fn guardar(&self, id: Option<String>) -> Result<(), ErrorDeGoogle>;
}

/// Lo hecho en Google, para anotarlo todo junto en la base.
enum Hecho {
    Borrado(i64),
    Anotado { recordatorio_id: i64, evento_id: String, firma: String },
}

/// Por qué se corta la carga.
enum Corte {
    Google(ErrorDeGoogle),
    /// Google ya no tiene el calendario "Colmena": alguien lo borró.
    SinCalendario,
}

impl From<ErrorDeGoogle> for Corte {
    fn from(err: ErrorDeGoogle) -> Self {
        Corte::Google(err)
    }
}

/// Un error que no es de un evento en particular (permiso, cuota, Google caído o sin red): frena la carga.
fn frena_todo(err: &ErrorDeGoogle) -> bool {
    match err {
        ErrorDeGoogle::Respuesta { estado, .. } => matches!(estado, 401 | 403 | 429) || *estado >= 500,
        _ => true,
    }
}

/// Si Google dice que lo que se toca ya no está (404 o 410).
fn no_esta(err: &ErrorDeGoogle) -> bool {
    matches!(err, ErrorDeGoogle::Respuesta { estado: 404 | 410, .. })
}

fn de_la_base(err: impl std::fmt::Display) -> ErrorDeGoogle {
    ErrorDeGoogle::Otro(format!("No se pudo leer la base de datos: {err}"))
}

pub struct CargaDelCalendario<A> {
    base: Arc<Mutex<Base>>,
    api: A,
    ids: Box<dyn IdDelCalendario>,
    zona: String,
}

impl<A: ApiDeCalendar> CargaDelCalendario<A> {
    /// `zona` es la zona horaria de la PC, como `America/Argentina/Buenos_Aires`.
    pub fn new(base: Arc<Mutex<Base>>, api: A, ids: Box<dyn IdDelCalendario>, zona: String) -> Self {
        CargaDelCalendario { base, api, ids, zona }
    }

    pub async fn correr(&self) -> Result<(), ErrorDeGoogle> {
        match self.cargar_en(&self.calendario().await?).await {
            Err(Corte::SinCalendario) => {
                // Se arma de nuevo, con todos sus eventos.
                self.olvidar()?;
                match self.cargar_en(&self.calendario().await?).await {
                    Err(Corte::SinCalendario) => Err(ErrorDeGoogle::Otro("Google Calendar no encuentra el calendario recién creado.".into())),
                    Err(Corte::Google(err)) => Err(err),
                    Ok(()) => Ok(()),
                }
            }
            Err(Corte::Google(err)) => Err(err),
            Ok(()) => Ok(()),
        }
    }

    /// Cuántas entregas hay cargadas en el calendario.
    pub fn cantidad(&self) -> i64 {
        let base = self.base.lock().unwrap();
        base.conexion().query_row("SELECT COUNT(*) FROM calendario_eventos", [], |f| f.get(0)).unwrap_or(0)
    }

    /// Al desconectar: borra de Google el calendario "Colmena" entero, con sus avisos, y se olvida de él.
    pub async fn borrar(&self) -> Result<(), ErrorDeGoogle> {
        if let Some(calendario) = self.ids.leer() {
            match self.api.borrar_calendario(&calendario).await {
                Err(err) if !no_esta(&err) => return Err(err),
                _ => {}
            }
        }
        self.olvidar()
    }

    /// Se olvida del calendario y sus eventos, sin tocar Google.
    pub fn olvidar(&self) -> Result<(), ErrorDeGoogle> {
        self.base.lock().unwrap().escribir(|tx| tx.execute("DELETE FROM calendario_eventos", [])).map_err(de_la_base)?;
        self.ids.guardar(None)
    }

    async fn calendario(&self) -> Result<String, ErrorDeGoogle> {
        if let Some(guardado) = self.ids.leer() {
            return Ok(guardado);
        }
        let id = self.api.crear_calendario(NOMBRE_DEL_CALENDARIO, &self.zona).await?;
        self.ids.guardar(Some(id.clone()))?;
        Ok(id)
    }

    /// Los recordatorios que van, por id, y los eventos ya anotados: `recordatorio_id → (evento_id, firma)`.
    fn leer(&self) -> Result<(Vec<(i64, EntregaEnCalendario)>, HashMap<i64, (String, String)>), ErrorDeGoogle> {
        let base = self.base.lock().unwrap();
        let mut consulta = base
            .conexion()
            .prepare(
                "SELECT r.id, r.titulo, r.vence, c.nombre, r.formato
                 FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
                 WHERE r.estado IN ('confirmado', 'vencido')",
            )
            .map_err(de_la_base)?;
        let queridos = consulta
            .query_map([], |f| Ok((f.get(0)?, EntregaEnCalendario { titulo: f.get(1)?, vence: f.get(2)?, materia: f.get(3)?, formato: f.get(4)? })))
            .and_then(|filas| filas.collect::<rusqlite::Result<Vec<_>>>())
            .map_err(de_la_base)?;
        let mut consulta = base.conexion().prepare("SELECT recordatorio_id, evento_id, firma FROM calendario_eventos").map_err(de_la_base)?;
        let anotados = consulta
            .query_map([], |f| Ok((f.get(0)?, (f.get(1)?, f.get(2)?))))
            .and_then(|filas| filas.collect::<rusqlite::Result<HashMap<_, _>>>())
            .map_err(de_la_base)?;
        Ok((queridos, anotados))
    }

    async fn cargar_en(&self, calendario: &str) -> Result<(), Corte> {
        let (queridos, anotados) = self.leer()?;
        let mut hechos: Vec<Hecho> = vec![];
        // Un evento que Google rechaza no frena a los demás: se sigue, y al final se avisa cuáles fallaron.
        let mut rechazados: Vec<String> = vec![];
        let resultado = async {
            let ids_queridos: Vec<i64> = queridos.iter().map(|(id, _)| *id).collect();
            for (id, (evento_id, _)) in anotados.iter().filter(|(id, _)| !ids_queridos.contains(id)) {
                match self.api.borrar_evento(calendario, evento_id).await {
                    Ok(()) => hechos.push(Hecho::Borrado(*id)),
                    Err(err) if no_esta(&err) => hechos.push(Hecho::Borrado(*id)),
                    Err(err) if frena_todo(&err) => return Err(Corte::Google(err)),
                    Err(err) => rechazados.push(format!("evento {evento_id} ({})", err.mensaje())),
                }
            }
            for (id, entrega) in &queridos {
                let evento = evento_de(entrega, &self.zona);
                let firma = serde_json::to_string(&evento).unwrap_or_default();
                let anterior = anotados.get(id);
                if anterior.is_some_and(|(_, anterior)| *anterior == firma) {
                    continue;
                }
                let evento_id = anterior.map_or_else(|| id_del_evento(*id), |(evento_id, _)| evento_id.clone());
                match self.subir(calendario, &evento_id, &evento, anterior.is_some()).await {
                    Ok(()) => hechos.push(Hecho::Anotado { recordatorio_id: *id, evento_id, firma }),
                    Err(Corte::Google(err)) if !frena_todo(&err) => rechazados.push(format!("{} ({})", entrega.titulo, err.mensaje())),
                    Err(corte) => return Err(corte),
                }
            }
            Ok(())
        }
        .await;
        // Lo hecho en Google se anota todo junto, en una sola escritura de la base, aunque la carga se haya cortado.
        if !hechos.is_empty() {
            let anotar = self.base.lock().unwrap().escribir(|tx| {
                for hecho in &hechos {
                    match hecho {
                        Hecho::Borrado(id) => tx.execute("DELETE FROM calendario_eventos WHERE recordatorio_id = ?", [id])?,
                        Hecho::Anotado { recordatorio_id, evento_id, firma } => tx.execute(
                            "INSERT OR REPLACE INTO calendario_eventos (recordatorio_id, evento_id, firma) VALUES (?, ?, ?)",
                            params![recordatorio_id, evento_id, firma],
                        )?,
                    };
                }
                Ok(())
            });
            anotar.map_err(de_la_base)?;
        }
        resultado?;
        if !rechazados.is_empty() {
            let cuantos = if rechazados.len() == 1 { "un evento".to_string() } else { format!("{} eventos", rechazados.len()) };
            return Err(Corte::Google(ErrorDeGoogle::Otro(format!("Google Calendar no aceptó {cuantos}: {}", rechazados.join("; ")))));
        }
        Ok(())
    }

    /// Cambia el evento, o lo crea si no estaba anotado o si alguien lo borró en Google.
    async fn subir(&self, calendario: &str, evento_id: &str, evento: &EventoDeCalendario, anotado: bool) -> Result<(), Corte> {
        if anotado {
            match self.api.cambiar_evento(calendario, evento_id, evento).await {
                Ok(()) => return Ok(()),
                Err(err) if no_esta(&err) => {}
                Err(err) => return Err(err.into()),
            }
        }
        match self.api.crear_evento(calendario, evento_id, evento).await {
            Ok(()) => Ok(()),
            // No se puede crear un evento en un calendario que no está: lo borraron.
            Err(ErrorDeGoogle::Respuesta { estado: 404, .. }) => Err(Corte::SinCalendario),
            // Ya existe: se creó en una carga que se cortó antes de anotarlo, o se borró y se vuelve a necesitar.
            Err(ErrorDeGoogle::Respuesta { estado: 409, .. }) => Ok(self.api.cambiar_evento(calendario, evento_id, evento).await?),
            Err(err) => Err(err.into()),
        }
    }
}

#[cfg(test)]
mod tests;
