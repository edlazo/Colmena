//! Lo que cambia los recordatorios, como `ReminderStore` (`src/core/db/reminders.ts`): los que crea la
//! persona y los que se detectan en MIeL, en una sola lista.
//!
//! - Los detectados nacen "por verificar"; confirmarlos o editarlos los pasa a confirmado.
//! - Los creados a mano nacen confirmados.
//! - Un confirmado queda entregado cuando MIeL muestra la entrega, o vencido si pasa la fecha.
//! - Una vuelta nunca pisa lo que la persona editó: solo agrega fuentes o propone fechas.

use std::sync::{Arc, Mutex};

use chrono::{Duration, NaiveDate};
use rusqlite::{params, params_from_iter, OptionalExtension, Transaction};

use super::plazos::{buscar_plazos, menciona_un_plazo, Plazo};
use crate::base::{Base, ErrorDeBase};
use crate::ciclo::RelojLocal;
use crate::paginas::es_docente;

/// Última entrega de la práctica `p`, comparable con la fecha de una corrección (`aaaa-mm-ddThh:mm:ss`). La
/// del historial tiene hora. Si todavía no se abrió el detalle se usa la de la lista, que puede traer solo el
/// día: cuenta como hecha al final de ese día. Un texto que no es una fecha queda por encima de cualquier
/// fecha, o sea como entregada.
const ULTIMA_ENTREGA: &str = "COALESCE(
  (SELECT MAX(h.fecha) FROM practica_historial h WHERE h.comision_id = p.comision_id AND h.practica_id = p.id AND h.tipo = 'entrega'),
  CASE WHEN p.entrega GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' THEN p.entrega || 'T23:59:59' ELSE p.entrega END)";

/// Días que se buscan hacia atrás para unir una prórroga sin fecha anterior con su recordatorio.
const DIAS_DE_UNA_PRORROGA: i64 = 21;

/// Los estados en los que un recordatorio todavía importa.
const ACTIVO: &str = "estado IN ('por_verificar', 'confirmado', 'vencido') AND comision_id IS ?";

/// Un recordatorio que crea la persona. `vence` es `aaaa-mm-ddThh:mm`, en hora local.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manual {
    pub titulo: String,
    pub vence: String,
    pub comision_id: Option<String>,
    pub practica_id: Option<String>,
    pub formato: Option<String>,
    pub notas: Option<String>,
}

/// Lo que se puede editar. `None` deja el campo como estaba; en formato y notas, `Some(None)` lo borra.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cambios {
    pub titulo: Option<String>,
    pub vence: Option<String>,
    pub formato: Option<Option<String>>,
    pub notas: Option<Option<String>>,
}

/// Un plazo encontrado en lo que se leyó de MIeL, con su fuente.
#[derive(Clone)]
struct Candidato {
    tipo: &'static str,
    fuente_id: String,
    comision_id: Option<String>,
    practica_id: Option<String>,
    titulo: String,
    enlace: String,
    plazo: Plazo,
}

type Oyente = Box<dyn Fn() + Send + Sync>;
type Resultado<T> = Result<T, ErrorDeBase>;

pub struct Recordatorios {
    base: Arc<Mutex<Base>>,
    reloj: RelojLocal,
    oyentes: Vec<Oyente>,
}

impl Recordatorios {
    pub fn new(base: Arc<Mutex<Base>>, reloj: RelojLocal) -> Recordatorios {
        Recordatorios { base, reloj, oyentes: vec![] }
    }

    /// Avisa cuando la persona carga o cambia un recordatorio, ya guardado (Google Calendar lo toma
    /// enseguida). Lo que cambia una vuelta no avisa: después de cada vuelta ya se sincroniza.
    #[allow(dead_code)] // Lo usa Google Calendar, que todavía no está en Rust.
    pub fn al_cambiar(&mut self, oyente: impl Fn() + Send + Sync + 'static) {
        self.oyentes.push(Box::new(oyente));
    }

    /// Después de cada vuelta: crea los recordatorios de lo nuevo, propone los cambios de fecha y actualiza
    /// los estados. Devuelve cuántos recordatorios nuevos creó.
    pub fn refrescar(&self) -> Resultado<usize> {
        let ahora = self.sello();
        self.base.lock().unwrap().escribir(|tx| {
            let mut creados = 0;
            for candidato in candidatos(tx)? {
                if candidato.plazo.vence < ahora || procesado(tx, &candidato)? {
                    continue;
                }
                if aplicar(tx, &candidato, &ahora)? {
                    creados += 1;
                }
            }
            tx.execute(
                &format!(
                    "UPDATE recordatorios SET estado = 'entregado', cambio_el = ?
                     WHERE estado IN ('por_verificar', 'confirmado', 'vencido') AND practica_id IS NOT NULL
                       AND EXISTS (SELECT 1 FROM practicas p
                                   WHERE p.comision_id = recordatorios.comision_id AND p.id = recordatorios.practica_id AND p.entrega IS NOT NULL
                                     -- Si el plazo salió de una corrección, cuenta solo una entrega posterior a ella.
                                     AND NOT EXISTS (SELECT 1 FROM recordatorio_fuentes f
                                                     WHERE f.recordatorio_id = recordatorios.id AND f.tipo = 'correccion'
                                                       AND f.fuente_id >= p.comision_id || '/' || p.id || '/' || {ULTIMA_ENTREGA}))"
                ),
                [&ahora],
            )?;
            tx.execute("UPDATE recordatorios SET estado = 'vencido', cambio_el = ?1 WHERE estado = 'confirmado' AND vence < ?1", [&ahora])?;
            Ok(creados)
        })
    }

    /// Recordatorio creado a mano: nace confirmado. Devuelve su número.
    pub fn crear_a_mano(&self, manual: &Manual) -> Resultado<i64> {
        let ahora = self.sello();
        self.cambiar(|tx| {
            tx.execute(
                "INSERT INTO recordatorios (origen, estado, titulo, vence, comision_id, practica_id, formato, notas, creado_el, cambio_el)
                 VALUES ('manual', 'confirmado', ?, ?, ?, ?, ?, ?, ?, ?)",
                params![manual.titulo, manual.vence, manual.comision_id, manual.practica_id, manual.formato, manual.notas, ahora, ahora],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// Editar uno por verificar también lo confirma; uno vencido con una fecha nueva por delante vuelve a
    /// estar confirmado.
    pub fn editar(&self, id: i64, cambios: &Cambios) -> Resultado<()> {
        let ahora = self.sello();
        self.cambiar(|tx| {
            // Solo estos campos: los nombres van dentro del SQL y no pueden venir de afuera.
            if let Some(titulo) = &cambios.titulo {
                tx.execute("UPDATE recordatorios SET titulo = ? WHERE id = ?", params![titulo, id])?;
            }
            if let Some(vence) = &cambios.vence {
                tx.execute("UPDATE recordatorios SET vence = ? WHERE id = ?", params![vence, id])?;
            }
            if let Some(formato) = &cambios.formato {
                tx.execute("UPDATE recordatorios SET formato = ? WHERE id = ?", params![formato, id])?;
            }
            if let Some(notas) = &cambios.notas {
                tx.execute("UPDATE recordatorios SET notas = ? WHERE id = ?", params![notas, id])?;
            }
            tx.execute(
                "UPDATE recordatorios
                 SET estado = CASE WHEN estado = 'por_verificar' OR (estado = 'vencido' AND vence >= ?1) THEN 'confirmado' ELSE estado END,
                     cambio_el = ?1
                 WHERE id = ?2",
                params![ahora, id],
            )?;
            Ok(())
        })
    }

    pub fn confirmar(&self, id: i64) -> Resultado<()> {
        self.pasar(id, &["por_verificar"], "confirmado")
    }

    /// Uno vencido también: es la forma de sacarlo de la lista si ya no importa.
    pub fn descartar(&self, id: i64) -> Resultado<()> {
        self.pasar(id, &["por_verificar", "confirmado", "vencido"], "descartado")
    }

    /// "Lo entregó otro compañero": queda entregado sin enviar nada.
    pub fn marcar_entregado(&self, id: i64) -> Resultado<()> {
        self.pasar(id, &["por_verificar", "confirmado", "vencido"], "entregado")
    }

    /// "Volver a activar" uno descartado o dado por entregado por error: queda confirmado, o vencido si la
    /// fecha ya pasó.
    pub fn reactivar(&self, id: i64) -> Resultado<()> {
        let ahora = self.sello();
        self.cambiar(|tx| {
            tx.execute(
                "UPDATE recordatorios SET estado = CASE WHEN vence < ?1 THEN 'vencido' ELSE 'confirmado' END, cambio_el = ?1
                 WHERE id = ?2 AND estado IN ('descartado', 'entregado')",
                params![ahora, id],
            )?;
            Ok(())
        })
    }

    /// Acepta la fecha nueva de una prórroga. Si estaba vencido, vuelve a quedar confirmado.
    pub fn aceptar_la_propuesta(&self, id: i64) -> Resultado<()> {
        let ahora = self.sello();
        self.cambiar(|tx| {
            tx.execute(
                "UPDATE recordatorios
                 SET vence = propuesta_vence, propuesta_vence = NULL, propuesta_frase = NULL, cambio_el = ?,
                     estado = CASE estado WHEN 'vencido' THEN 'confirmado' ELSE estado END
                 WHERE id = ? AND propuesta_vence IS NOT NULL",
                params![ahora, id],
            )?;
            Ok(())
        })
    }

    pub fn rechazar_la_propuesta(&self, id: i64) -> Resultado<()> {
        let ahora = self.sello();
        self.cambiar(|tx| {
            tx.execute("UPDATE recordatorios SET propuesta_vence = NULL, propuesta_frase = NULL, cambio_el = ? WHERE id = ?", params![ahora, id])?;
            Ok(())
        })
    }

    fn pasar(&self, id: i64, desde: &[&str], a: &str) -> Resultado<()> {
        let ahora = self.sello();
        self.cambiar(|tx| {
            let consulta = format!(
                "UPDATE recordatorios SET estado = ?, cambio_el = ? WHERE id = ? AND estado IN ({})",
                vec!["?"; desde.len()].join(", ")
            );
            let valores: Vec<&dyn rusqlite::ToSql> = [&a as &dyn rusqlite::ToSql, &ahora, &id].into_iter().chain(desde.iter().map(|e| e as &dyn rusqlite::ToSql)).collect();
            tx.execute(&consulta, params_from_iter(valores))?;
            Ok(())
        })
    }

    /// Guarda un cambio de la persona y avisa.
    fn cambiar<T>(&self, cambio: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Resultado<T> {
        let resultado = self.base.lock().unwrap().escribir(cambio)?;
        self.oyentes.iter().for_each(|oyente| oyente());
        Ok(resultado)
    }

    fn sello(&self) -> String {
        (self.reloj)().format("%Y-%m-%dT%H:%M").to_string()
    }
}

/// Plazos en los mensajes y publicaciones de docentes, las prácticas, sus correcciones y el calendario.
fn candidatos(tx: &Transaction) -> rusqlite::Result<Vec<Candidato>> {
    let mut lista = vec![];
    let sin_plazo = || Plazo { vence: String::new(), frase: String::new(), plazo: false, prorroga: false, anterior: None };

    let mut consulta = tx.prepare("SELECT id, comision_id, asunto, fecha, texto, rol FROM mensajes WHERE texto IS NOT NULL")?;
    let mensajes = consulta.query_map([], |f| {
        Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, String>(3)?, f.get::<_, String>(4)?, f.get::<_, Option<String>>(5)?))
    })?;
    for mensaje in mensajes {
        let (id, comision, asunto, fecha, texto, rol) = mensaje?;
        if !es_docente(rol.as_deref().unwrap_or("")) {
            continue;
        }
        let enlace = format!("/mensajeria/verEntrada/comision/{comision}/pag/1/from/entrada/id/{id}");
        let base = Candidato { tipo: "mensaje", fuente_id: id, comision_id: Some(comision), practica_id: None, titulo: asunto, enlace, plazo: sin_plazo() };
        de_un_texto(&mut lista, base, &texto, &fecha);
    }

    // Del foro solo se guardan publicaciones de docentes.
    let mut consulta = tx.prepare(
        "SELECT p.id, p.texto, p.fecha, t.titulo, t.id, t.comision_id FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id",
    )?;
    let publicaciones = consulta.query_map([], |f| {
        Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, String>(3)?, f.get::<_, String>(4)?, f.get::<_, String>(5)?))
    })?;
    for publicacion in publicaciones {
        let (id, texto, fecha, titulo, tema, comision) = publicacion?;
        let enlace = format!("/forov2/mensajes/comision/{comision}/tema/{tema}");
        let base = Candidato { tipo: "foro", fuente_id: id, comision_id: Some(comision), practica_id: None, titulo, enlace, plazo: sin_plazo() };
        de_un_texto(&mut lista, base, &texto, &fecha);
    }

    let mut consulta = tx.prepare("SELECT id, comision_id, nombre, vencimiento FROM practicas WHERE vencimiento IS NOT NULL")?;
    let practicas = consulta.query_map([], |f| Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, String>(3)?)))?;
    for practica in practicas {
        let (id, comision, nombre, vencimiento) = practica?;
        // Un vencimiento que MIeL no escribe como fecha se ignora, como en Electron.
        if !empieza_con_un_dia(&vencimiento) {
            continue;
        }
        let hora = vencimiento.get(11..vencimiento.len().min(16)).unwrap_or("");
        lista.push(Candidato {
            tipo: "practica",
            enlace: format!("/portafolio/entregas/comision/{comision}/id/{id}"),
            plazo: plazo_fijo(&vencimiento[..10], hora, format!("Vencimiento en MIeL: {vencimiento}")),
            fuente_id: id.clone(),
            comision_id: Some(comision),
            practica_id: Some(id),
            titulo: nombre,
        });
    }

    // Una corrección puede pedir volver a entregar: el plazo queda enlazado a su práctica.
    let mut consulta = tx.prepare(
        "SELECT h.comision_id, h.practica_id, h.fecha, h.observaciones, p.nombre
         FROM practica_historial h JOIN practicas p ON p.comision_id = h.comision_id AND p.id = h.practica_id
         WHERE h.tipo = 'correccion' AND h.observaciones IS NOT NULL",
    )?;
    let correcciones = consulta.query_map([], |f| {
        Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, String>(3)?, f.get::<_, String>(4)?))
    })?;
    for correccion in correcciones {
        let (comision, practica, fecha, observaciones, nombre) = correccion?;
        let base = Candidato {
            tipo: "correccion",
            // Con la fecha al final: se compara con la de la entrega para saber si ya se volvió a entregar.
            fuente_id: format!("{comision}/{practica}/{fecha}"),
            enlace: format!("/portafolio/entregas/comision/{comision}/id/{practica}"),
            comision_id: Some(comision),
            practica_id: Some(practica),
            titulo: nombre,
            plazo: sin_plazo(),
        };
        de_un_texto(&mut lista, base, &observaciones, &fecha);
    }

    let mut consulta = tx.prepare("SELECT id, comision_id, nombre, fecha, horario FROM eventos")?;
    let eventos = consulta.query_map([], |f| {
        Ok((f.get::<_, i64>(0)?, f.get::<_, Option<String>>(1)?, f.get::<_, String>(2)?, f.get::<_, String>(3)?, f.get::<_, String>(4)?))
    })?;
    for evento in eventos {
        let (id, comision, nombre, fecha, horario) = evento?;
        // El calendario también tiene clases, consultas y feriados: solo cuentan entregas y exámenes.
        if !menciona_un_plazo(&nombre) {
            continue;
        }
        let frase = format!("Evento del calendario: {nombre}");
        lista.push(Candidato {
            tipo: "evento",
            fuente_id: id.to_string(),
            comision_id: comision,
            practica_id: None,
            enlace: "/calendario/calendario/".into(),
            plazo: plazo_fijo(&fecha, &hora_del_horario(&horario), frase),
            titulo: nombre,
        });
    }
    Ok(lista)
}

fn de_un_texto(lista: &mut Vec<Candidato>, base: Candidato, texto: &str, escrito: &str) {
    lista.extend(buscar_plazos(texto, escrito).into_iter().map(|plazo| Candidato { plazo, ..base.clone() }));
}

/// `aaaa-mm-dd` al principio, como el `/^\d{4}-\d{2}-\d{2}/` de Electron: no revisa que el día exista.
fn empieza_con_un_dia(texto: &str) -> bool {
    let b = texto.as_bytes();
    b.len() >= 10 && (0..10).all(|i| if i == 4 || i == 7 { b[i] == b'-' } else { b[i].is_ascii_digit() })
}

/// La hora con que empieza el horario de un evento (`19:00`, `9:30 a 11:00`), o nada.
fn hora_del_horario(horario: &str) -> String {
    let horas: String = horario.chars().take_while(char::is_ascii_digit).collect();
    let resto = &horario[horas.len()..];
    let minutos: String = resto.strip_prefix(':').unwrap_or("").chars().take_while(char::is_ascii_digit).collect();
    if (1..=2).contains(&horas.len()) && minutos.len() >= 2 { format!("{horas}:{}", &minutos[..2]) } else { String::new() }
}

fn plazo_fijo(dia: &str, hora: &str, frase: String) -> Plazo {
    let hora = if hora.is_empty() { "23:59" } else { hora };
    Plazo { vence: format!("{dia}T{hora}"), frase, plazo: true, prorroga: false, anterior: None }
}

/// Cada frase de cada fuente se procesa una sola vez, aunque la persona después descarte o edite.
fn procesado(tx: &Transaction, c: &Candidato) -> rusqlite::Result<bool> {
    tx.query_row(
        "SELECT 1 FROM recordatorio_fuentes WHERE tipo = ? AND fuente_id = ? AND frase = ?",
        params![c.tipo, c.fuente_id, c.plazo.frase],
        |_| Ok(()),
    )
    .optional()
    .map(|fila| fila.is_some())
}

/// Une el plazo a un recordatorio que ya existe, propone un cambio de fecha o crea uno nuevo. `true` si creó uno.
fn aplicar(tx: &Transaction, c: &Candidato, ahora: &str) -> rusqlite::Result<bool> {
    let dia = &c.plazo.vence[..10];
    let uno = |consulta: &str, valores: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<Option<(i64, String)>> {
        tx.query_row(consulta, valores, |f| Ok((f.get(0)?, f.get(1)?))).optional()
    };

    // Un cambio de fecha (prórroga en un texto, o el vencimiento de una práctica que cambió en MIeL).
    let movido = if let Some(practica) = &c.practica_id {
        uno(&format!("SELECT id, vence FROM recordatorios WHERE {ACTIVO} AND practica_id = ?"), &[&c.comision_id, practica])?
    } else if let (true, Some(anterior)) = (c.plazo.prorroga, &c.plazo.anterior) {
        uno(&format!("SELECT id, vence FROM recordatorios WHERE {ACTIVO} AND substr(vence, 1, 10) = ?"), &[&c.comision_id, anterior])?
    } else if c.plazo.prorroga {
        let desde = (NaiveDate::parse_from_str(dia, "%Y-%m-%d").unwrap_or_default() - Duration::days(DIAS_DE_UNA_PRORROGA)).format("%Y-%m-%d").to_string();
        let mut consulta = tx.prepare(&format!(
            "SELECT id, vence FROM recordatorios WHERE {ACTIVO} AND substr(vence, 1, 10) >= ? AND substr(vence, 1, 10) < ?"
        ))?;
        let cerca: Vec<(i64, String)> = consulta.query_map(params![c.comision_id, desde, dia], |f| Ok((f.get(0)?, f.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        // Sin la fecha anterior, solo se une si no hay dudas de a cuál se refiere.
        if cerca.len() == 1 { cerca.into_iter().next() } else { None }
    } else {
        None
    };
    if let Some((id, vence)) = movido {
        if &vence[..10.min(vence.len())] != dia {
            tx.execute(
                "UPDATE recordatorios SET propuesta_vence = ?, propuesta_frase = ?, cambio_el = ? WHERE id = ?",
                params![c.plazo.vence, c.plazo.frase, ahora, id],
            )?;
        }
        sumar_la_fuente(tx, id, c)?;
        return Ok(false);
    }
    // Una prórroga de algo que no se tenía registrado solo vale si también habla de una entrega.
    if c.plazo.prorroga && !c.plazo.plazo {
        return Ok(false);
    }

    // Como en Electron, el mismo plazo se reconoce por comisión y día: dos entregas el mismo día de la misma
    // materia quedan juntas.
    if let Some((id, _)) = uno(&format!("SELECT id, vence FROM recordatorios WHERE {ACTIVO} AND substr(vence, 1, 10) = ?"), &[&c.comision_id, &dia])? {
        sumar_la_fuente(tx, id, c)?;
        return Ok(false);
    }

    tx.execute(
        "INSERT INTO recordatorios (origen, estado, titulo, vence, comision_id, practica_id, creado_el, cambio_el)
         VALUES ('miel', 'por_verificar', ?, ?, ?, ?, ?, ?)",
        params![c.titulo, c.plazo.vence, c.comision_id, c.practica_id, ahora, ahora],
    )?;
    sumar_la_fuente(tx, tx.last_insert_rowid(), c)?;
    Ok(true)
}

fn sumar_la_fuente(tx: &Transaction, recordatorio: i64, c: &Candidato) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace) VALUES (?, ?, ?, ?, ?)",
        params![recordatorio, c.tipo, c.fuente_id, c.plazo.frase, c.enlace],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
