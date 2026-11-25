//! Los avisos, como `Notifier` y `NotificationStore` (`src/core/notifications/`): deciden cuándo avisar
//! (después de cada vuelta, cada minuto por las entregas que se acercan, cuando salta el freno), guardan
//! todo en el historial y nunca repiten un aviso. Mostrarlos (Windows o la ventana) lo decide quien los usa.

mod planificador;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Local};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::Serialize;

use crate::base::{Base, ErrorDeBase};
use crate::panel::iso;

/// Si una vuelta trae más que esto, sale un solo aviso con el resumen.
pub const MAXIMO_POR_SEPARADO: usize = 3;

/// Desde cuándo la app avisa novedades: lo anterior a empezar a avisar no se avisa.
const AVISA_DESDE: &str = "notificaciones_desde";

/// El historial se guarda 30 días, como el registro de actividad.
const DIAS_QUE_SE_GUARDA: i64 = 30;

/// De qué es un aviso (`NotificationKind` de `src/shared/notifications.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    /// Se detectó una fecha de entrega para verificar.
    Recordatorio,
    /// Una entrega confirmada se acerca (3 días, 1 día, 3 horas antes).
    Entrega,
    /// Posible cambio de fecha de una entrega.
    Prorroga,
    Practica,
    /// Un mensaje o una publicación de un docente.
    Docente,
    Correccion,
    /// La sincronización se detuvo.
    Freno,
    /// Una entrega hecha desde Colmena ya figura en MIeL.
    #[allow(dead_code)] // Lo usan las entregas, que todavía no están en Rust.
    Registrada,
    /// Terminó de bajarse el material de una materia.
    Material,
}

impl Tipo {
    fn texto(self) -> &'static str {
        match self {
            Tipo::Recordatorio => "recordatorio",
            Tipo::Entrega => "entrega",
            Tipo::Prorroga => "prorroga",
            Tipo::Practica => "practica",
            Tipo::Docente => "docente",
            Tipo::Correccion => "correccion",
            Tipo::Freno => "freno",
            Tipo::Registrada => "registrada",
            Tipo::Material => "material",
        }
    }
}

/// Un aviso antes de guardarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nueva {
    /// Identifica de qué es: la misma clave nunca se avisa dos veces.
    pub clave: String,
    pub tipo: Tipo,
    pub titulo: String,
    pub cuerpo: String,
    pub enlace: Option<String>,
    /// Materia, para agrupar varios avisos en uno. No se guarda.
    pub materia: Option<String>,
}

/// Lo que se le muestra a la persona: un aviso de Windows y, con la ventana al frente, uno en la app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mostrado {
    pub tipo: Tipo,
    pub titulo: String,
    pub cuerpo: String,
    pub enlace: Option<String>,
    /// Junta varias novedades en un solo aviso.
    pub resumen: bool,
}

impl From<&Nueva> for Mostrado {
    fn from(nueva: &Nueva) -> Self {
        Mostrado { tipo: nueva.tipo, titulo: nueva.titulo.clone(), cuerpo: nueva.cuerpo.clone(), enlace: nueva.enlace.clone(), resumen: false }
    }
}

pub type Mostrar = Box<dyn Fn(Mostrado) + Send + Sync>;
pub type RelojLocal = Arc<dyn Fn() -> DateTime<Local> + Send + Sync>;
type Oyente = Box<dyn Fn() + Send + Sync>;

/// Una entrega hecha desde Colmena que ya figura en el historial de la práctica.
#[allow(dead_code)] // La usan las entregas, que todavía no están en Rust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntregaHecha {
    pub comision_id: String,
    pub practica_id: String,
    pub fecha: String,
    pub numero: Option<i64>,
}

pub struct Avisador {
    base: Arc<Mutex<Base>>,
    mostrar: Mostrar,
    reloj: RelojLocal,
    oyentes: Vec<Oyente>,
    /// Los avisos se procesan de a uno: una vuelta y el reloj nunca se pisan.
    de_a_uno: Mutex<()>,
}

type Resultado<T> = Result<T, ErrorDeBase>;

impl Avisador {
    pub fn new(base: Arc<Mutex<Base>>, mostrar: Mostrar, reloj: RelojLocal) -> Avisador {
        Avisador { base, mostrar, reloj, oyentes: vec![], de_a_uno: Mutex::new(()) }
    }

    /// Se llama cuando el historial suma algo.
    pub fn al_cambiar(&mut self, oyente: impl Fn() + Send + Sync + 'static) {
        self.oyentes.push(Box::new(oyente));
    }

    /// Después de cada vuelta de sincronización: las novedades, o un resumen si son muchas.
    pub fn despues_de_la_vuelta(&self) -> Resultado<()> {
        let _uno = self.de_a_uno.lock().unwrap();
        let desde = self.avisa_desde()?;
        let ahora = (self.reloj)();
        let novedades = planificador::novedades(self.base.lock().unwrap().conexion(), ahora, &desde)?;
        let agregadas = self.agregar(novedades)?;
        if agregadas.len() > MAXIMO_POR_SEPARADO {
            (self.mostrar)(resumen(&agregadas));
        } else {
            agregadas.iter().for_each(|nueva| (self.mostrar)(nueva.into()));
        }
        self.avisar_cambio(agregadas.len());
        Ok(())
    }

    /// Cada minuto: los avisos de 3 días, 1 día y 3 horas antes de una entrega.
    pub fn cada_minuto(&self) -> Resultado<()> {
        let _uno = self.de_a_uno.lock().unwrap();
        let ahora = (self.reloj)();
        let por_vencer = planificador::por_vencer(self.base.lock().unwrap().conexion(), ahora)?;
        self.mostrar_todas(por_vencer)
    }

    /// Cuando salta el freno de emergencia. `desde` es desde cuándo está detenido (ISO).
    pub fn freno_activado(&self, motivo: &str, desde: &str) -> Resultado<()> {
        let _uno = self.de_a_uno.lock().unwrap();
        self.mostrar_todas(vec![Nueva {
            clave: format!("freno:{desde}"),
            tipo: Tipo::Freno,
            titulo: "Sincronización detenida".into(),
            cuerpo: motivo.into(),
            enlace: None,
            materia: None,
        }])
    }

    /// "Entrega registrada": una entrega hecha desde Colmena ya figura en MIeL.
    #[allow(dead_code)] // Lo llaman las entregas, que todavía no están en Rust.
    pub fn entrega_registrada(&self, entrega: &EntregaHecha) -> Resultado<()> {
        let _uno = self.de_a_uno.lock().unwrap();
        let (comision, practica_id) = (&entrega.comision_id, &entrega.practica_id);
        let encontrada: Option<(Option<String>, Option<String>)> = self.base.lock().unwrap().conexion().query_row(
            "SELECT p.nombre, c.nombre FROM comisiones c LEFT JOIN practicas p ON p.comision_id = c.id AND p.id = ? WHERE c.id = ?",
            [practica_id, comision],
            |f| Ok((f.get(0)?, f.get(1)?)),
        ).optional()?;
        let (practica, materia) = encontrada.unwrap_or_default();
        let cual = match (practica.filter(|p| !p.is_empty()), entrega.numero.filter(|n| *n != 0)) {
            (Some(practica), Some(numero)) => format!("{practica}, como {numero}.ª entrega. "),
            (Some(practica), None) => format!("{practica}. "),
            (None, _) => String::new(),
        };
        let de_la_materia = materia.filter(|m| !m.is_empty()).map_or(String::new(), |m| format!("{m}."));
        self.mostrar_todas(vec![Nueva {
            clave: format!("registrada:{comision}:{practica_id}:{}", entrega.fecha),
            tipo: Tipo::Registrada,
            titulo: "Entrega registrada".into(),
            cuerpo: format!("{cual}{de_la_materia}").trim().to_string(),
            enlace: Some(format!("/portafolio/entregas/comision/{comision}/id/{practica_id}")),
            materia: None,
        }])
    }

    /// "Material cargado": terminó la primera bajada del material de una materia. No es "nuevo": casi todo
    /// estaba desde el primer día. Una materia sin archivos no avisa.
    #[allow(dead_code)] // Lo llama la bajada del material, que todavía no está en Rust.
    pub fn material_cargado(&self, comisiones: &[String]) -> Resultado<()> {
        let _uno = self.de_a_uno.lock().unwrap();
        let mut nuevas = vec![];
        for id in comisiones {
            let fila: Option<(String, Option<String>, i64, i64)> = self.base.lock().unwrap().conexion().query_row(
                "SELECT c.nombre, c.material_bajado_el, COUNT(m.id),
                   COALESCE(SUM(CASE WHEN m.bajado_de = m.subida || '|' || COALESCE(m.bytes, '') THEN 1 ELSE 0 END), 0)
                 FROM comisiones c LEFT JOIN material m ON m.comision_id = c.id AND m.tipo = 'archivo'
                 WHERE c.id = ? GROUP BY c.id",
                [id],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)),
            ).optional()?;
            let Some((materia, bajado_el, total, bajados)) = fila.filter(|(_, _, total, _)| *total > 0) else { continue };
            nuevas.push(Nueva {
                clave: format!("material:{id}:{}", bajado_el.as_deref().unwrap_or("null")),
                tipo: Tipo::Material,
                titulo: "Material cargado".into(),
                cuerpo: texto_del_material(&materia, bajados, total),
                enlace: None,
                materia: None,
            });
        }
        self.mostrar_todas(nuevas)
    }

    /// Las guarda, muestra cada una de las que no se habían avisado y avisa el cambio.
    fn mostrar_todas(&self, nuevas: Vec<Nueva>) -> Resultado<()> {
        let agregadas = self.agregar(nuevas)?;
        agregadas.iter().for_each(|nueva| (self.mostrar)(nueva.into()));
        self.avisar_cambio(agregadas.len());
        Ok(())
    }

    /// Guarda las que no se habían avisado y devuelve solo esas, en el mismo orden, como `NotificationStore.add`.
    fn agregar(&self, nuevas: Vec<Nueva>) -> Resultado<Vec<Nueva>> {
        if nuevas.is_empty() {
            return Ok(vec![]);
        }
        let ahora = (self.reloj)();
        let momento = iso(ahora.fixed_offset());
        let hasta = iso((ahora - Duration::days(DIAS_QUE_SE_GUARDA)).fixed_offset());
        self.base.lock().unwrap().escribir(|tx| {
            let mut agregadas = vec![];
            for nueva in nuevas {
                if ya_avisada(tx, &nueva.clave)? {
                    continue;
                }
                tx.execute(
                    "INSERT INTO notificaciones (clave, tipo, titulo, cuerpo, enlace, creada_el) VALUES (?, ?, ?, ?, ?, ?)",
                    params![nueva.clave, nueva.tipo.texto(), nueva.titulo, nueva.cuerpo, nueva.enlace, momento],
                )?;
                agregadas.push(nueva);
            }
            tx.execute("DELETE FROM notificaciones WHERE creada_el < ?", [&hasta])?;
            Ok(agregadas)
        })
    }

    fn avisa_desde(&self) -> Resultado<String> {
        let mut base = self.base.lock().unwrap();
        if let Some(desde) = base.ajuste(AVISA_DESDE)?.filter(|desde| !desde.is_empty()) {
            return Ok(desde);
        }
        let ahora = iso((self.reloj)().fixed_offset());
        base.escribir(|tx| tx.execute("INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)", [AVISA_DESDE, &ahora]))?;
        Ok(ahora)
    }

    fn avisar_cambio(&self, agregadas: usize) {
        if agregadas > 0 {
            self.oyentes.iter().for_each(|oyente| oyente());
        }
    }
}

/// Marca todo el historial como leído.
pub fn marcar_todo_leido(base: &mut Base, ahora: DateTime<Local>) -> Resultado<()> {
    let momento = iso(ahora.fixed_offset());
    base.escribir(|tx| tx.execute("UPDATE notificaciones SET leida_el = ? WHERE leida_el IS NULL", [momento])).map(|_| ())
}

fn ya_avisada(tx: &Transaction, clave: &str) -> rusqlite::Result<bool> {
    Ok(tx.query_row("SELECT 1 FROM notificaciones WHERE clave = ?", [clave], |_| Ok(())).optional()?.is_some())
}

/// "Álgebra: 12 archivos.", o cuántos faltan si alguno no se pudo bajar.
#[allow(dead_code)] // Lo usa la bajada del material, que todavía no está en Rust.
pub fn texto_del_material(materia: &str, bajados: i64, total: i64) -> String {
    let archivos = |n: i64| if n == 1 { "1 archivo".to_string() } else { format!("{n} archivos") };
    if bajados == total {
        return format!("{materia}: {}.", archivos(total));
    }
    let faltan = total - bajados;
    let cuantos = if faltan == 1 { "Uno no se pudo bajar".to_string() } else { format!("{faltan} no se pudieron bajar") };
    format!("{materia}: {bajados} de {}. {cuantos}: se reintenta solo.", archivos(total))
}

/// "5 novedades en 3 materias", o en una sola materia, nombrándola.
fn resumen(agregadas: &[Nueva]) -> Mostrado {
    let mut materias: Vec<&str> = vec![];
    for materia in agregadas.iter().filter_map(|n| n.materia.as_deref()).filter(|m| !m.is_empty()) {
        if !materias.contains(&materia) {
            materias.push(materia);
        }
    }
    let donde = match materias.len() {
        0 => String::new(),
        1 => format!("en {}", materias[0]),
        n => format!("en {n} materias"),
    };
    Mostrado {
        tipo: Tipo::Docente,
        titulo: format!("{} novedades {donde}", agregadas.len()).trim().to_string(),
        cuerpo: "Abrí Colmena para verlas.".into(),
        enlace: None,
        resumen: true,
    }
}

#[cfg(test)]
mod tests;
