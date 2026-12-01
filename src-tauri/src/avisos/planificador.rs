//! Qué avisar a partir de lo que hay en la base, como `NotificationPlanner`
//! (`src/core/notifications/planner.ts`). No guarda nada: las claves permiten que el historial descarte lo
//! que ya se avisó.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike};
use rusqlite::{params, Connection};

use super::{Nueva, Tipo};
use crate::horarios::medianoche;
use crate::paginas::es_docente;
use crate::panel::iso;

/// Avisos antes de una entrega confirmada: el más urgente que ya corresponda. Google Calendar avisa en los mismos
/// momentos, en milisegundos antes de la entrega.
pub(crate) const AVISOS_ANTES: [(&str, i64); 3] = [("3h", 3 * HORA), ("1d", DIA), ("3d", 3 * DIA)];

const MINUTO: i64 = 60_000;
const HORA: i64 = 60 * MINUTO;
const DIA: i64 = 24 * HORA;

/// Las novedades se buscan en la última semana: más atrás ya no es un aviso útil.
const VENTANA_DE_NOVEDADES: i64 = 7 * DIA;

const DIAS_DE_LA_SEMANA: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];

/// Novedades que la app vio desde `desde` (ISO): fechas detectadas, prórrogas, prácticas, docentes y correcciones.
pub fn novedades(base: &Connection, ahora: DateTime<Local>, desde: &str) -> rusqlite::Result<Vec<Nueva>> {
    let hace_una_semana = ahora - Duration::milliseconds(VENTANA_DE_NOVEDADES);
    let desde = DateTime::parse_from_rfc3339(desde).map_or(hace_una_semana, |d| d.with_timezone(&Local).max(hace_una_semana));
    let (en_iso, en_hora_local) = (iso(desde.fixed_offset()), sello_local(desde));
    let mut todas = detectadas(base, ahora, &en_hora_local)?;
    todas.extend(prorrogas(base, &en_hora_local)?);
    todas.extend(practicas_nuevas(base, &en_iso)?);
    todas.extend(docentes(base, &en_iso)?);
    todas.extend(correcciones(base, &en_iso)?);
    Ok(todas)
}

/// Para cada entrega confirmada, el aviso más urgente que ya corresponde (3 días, 1 día o 3 horas antes).
pub fn por_vencer(base: &Connection, ahora: DateTime<Local>) -> rusqlite::Result<Vec<Nueva>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, r.vence, c.nombre,
                CASE WHEN r.practica_id IS NOT NULL AND r.comision_id IS NOT NULL
                     THEN '/portafolio/entregas/comision/' || r.comision_id || '/id/' || r.practica_id END
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.estado = 'confirmado' AND r.vence > ?",
    )?;
    let filas = consulta.query_map([sello_local(ahora)], |f| {
        Ok((f.get::<_, i64>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, Option<String>>(3)?, f.get::<_, Option<String>>(4)?))
    })?;
    let mut nuevas = vec![];
    for fila in filas {
        let (id, titulo, vence_texto, materia, enlace) = fila?;
        let Some(vence) = leer_hora_local(&vence_texto) else { continue };
        let quedan = (vence - ahora).num_milliseconds();
        let Some((clave, _)) = AVISOS_ANTES.iter().find(|(_, antes)| quedan <= *antes) else { continue };
        let de_la_materia = materia.as_ref().map_or(String::new(), |m| format!("{m}. "));
        // Con la práctica enlazada se sabe si se entregó: confirmado quiere decir que todavía no.
        let todavia = if enlace.is_some() { " Todavía no figura entregada." } else { "" };
        nuevas.push(Nueva {
            clave: format!("entrega:{id}:{clave}:{vence_texto}"),
            tipo: Tipo::Entrega,
            titulo: titulo_de_la_entrega(&titulo, vence, ahora),
            cuerpo: format!("{de_la_materia}Cierra el {}.{todavia}", fecha_larga(vence)),
            materia,
            enlace,
        });
    }
    Ok(nuevas)
}

fn detectadas(base: &Connection, ahora: DateTime<Local>, desde: &str) -> rusqlite::Result<Vec<Nueva>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, r.vence, c.nombre,
                (SELECT f.enlace FROM recordatorio_fuentes f WHERE f.recordatorio_id = r.id ORDER BY f.rowid LIMIT 1)
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.origen = 'miel' AND r.estado = 'por_verificar' AND r.creado_el >= ? AND r.vence > ?",
    )?;
    let filas = consulta.query_map(params![desde, sello_local(ahora)], |f| {
        Ok((f.get::<_, i64>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, Option<String>>(3)?, f.get::<_, Option<String>>(4)?))
    })?;
    let mut nuevas = vec![];
    for fila in filas {
        let (id, titulo, vence, materia, enlace) = fila?;
        let Some(vence) = leer_hora_local(&vence) else { continue };
        nuevas.push(Nueva {
            clave: format!("recordatorio:{id}"),
            tipo: Tipo::Recordatorio,
            titulo: format!("{titulo} cierra el {}", fecha_corta(vence)),
            cuerpo: format!("{}Verificalo en Colmena para recibir avisos.", materia.as_ref().map_or(String::new(), |m| format!("{m}. "))),
            enlace,
            materia,
        });
    }
    Ok(nuevas)
}

fn prorrogas(base: &Connection, desde: &str) -> rusqlite::Result<Vec<Nueva>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, r.vence, r.propuesta_vence, c.nombre
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.propuesta_vence IS NOT NULL AND r.cambio_el >= ? AND r.estado IN ('por_verificar', 'confirmado', 'vencido')",
    )?;
    let filas = consulta.query_map([desde], |f| {
        Ok((f.get::<_, i64>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, String>(3)?, f.get::<_, Option<String>>(4)?))
    })?;
    let mut nuevas = vec![];
    for fila in filas {
        let (id, titulo, vence, propuesta, materia) = fila?;
        let (Some(antes), Some(despues)) = (leer_hora_local(&vence), leer_hora_local(&propuesta)) else { continue };
        nuevas.push(Nueva {
            clave: format!("prorroga:{id}:{propuesta}"),
            tipo: Tipo::Prorroga,
            titulo: format!("{titulo}: {} → {}", dia_y_mes(antes), dia_y_mes(despues)),
            cuerpo: format!("{}Posible prórroga: aceptala o ignorala en Colmena.", materia.as_ref().map_or(String::new(), |m| format!("{m}. "))),
            enlace: None,
            materia,
        });
    }
    Ok(nuevas)
}

fn practicas_nuevas(base: &Connection, desde: &str) -> rusqlite::Result<Vec<Nueva>> {
    let mut consulta = base.prepare(
        "SELECT p.id, p.comision_id, p.nombre, p.vencimiento, c.nombre
         FROM practicas p JOIN comisiones c ON c.id = p.comision_id
         WHERE p.id <> '0' AND p.previo = 0 AND p.visto_el >= ?",
    )?;
    let filas = consulta.query_map([desde], |f| {
        Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?, f.get::<_, Option<String>>(3)?, f.get::<_, String>(4)?))
    })?;
    filas
        .map(|fila| {
            let (id, comision, nombre, vencimiento, materia) = fila?;
            let cierra = vencimiento.as_deref().filter(|v| empieza_con_fecha(v)).and_then(leer_hora_local);
            Ok(Nueva {
                clave: format!("practica:{comision}:{id}"),
                tipo: Tipo::Practica,
                titulo: format!("Práctica nueva: {nombre}"),
                cuerpo: match cierra {
                    Some(cierra) => format!("{materia}. Cierra el {}.", fecha_larga(cierra)),
                    None => format!("{materia}."),
                },
                enlace: Some(format!("/portafolio/entregas/comision/{comision}/id/{id}")),
                materia: None,
            })
        })
        .collect()
}

fn docentes(base: &Connection, desde: &str) -> rusqlite::Result<Vec<Nueva>> {
    let mut consulta = base.prepare(
        "SELECT m.id, m.comision_id, m.asunto, m.remitente, m.rol, c.nombre
         FROM mensajes m JOIN comisiones c ON c.id = m.comision_id
         WHERE m.previo = 0 AND m.visto_el >= ?",
    )?;
    let filas = consulta.query_map([desde], |f| {
        Ok((
            f.get::<_, String>(0)?,
            f.get::<_, String>(1)?,
            f.get::<_, String>(2)?,
            f.get::<_, String>(3)?,
            f.get::<_, Option<String>>(4)?,
            f.get::<_, String>(5)?,
        ))
    })?;
    let mut nuevas = vec![];
    for fila in filas {
        let (id, comision, asunto, remitente, rol, materia) = fila?;
        // Sin abrir no se sabe el rol: casi todos los mensajes son de docentes, así que se avisa igual.
        if rol.as_deref().is_some_and(|rol| !es_docente(rol)) {
            continue;
        }
        nuevas.push(Nueva {
            clave: format!("mensaje:{id}"),
            tipo: Tipo::Docente,
            titulo: match &rol {
                Some(rol) if !rol.is_empty() => format!("{remitente}, {rol}"),
                _ => remitente,
            },
            cuerpo: format!("{asunto}. {materia}."),
            enlace: Some(format!("/mensajeria/verEntrada/comision/{comision}/pag/1/from/entrada/id/{id}")),
            materia: Some(materia),
        });
    }

    let mut consulta = base.prepare(
        "SELECT p.id, p.tema_id, t.comision_id, t.titulo, p.autor, c.nombre
         FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id JOIN comisiones c ON c.id = t.comision_id
         WHERE p.previo = 0 AND p.visto_el >= ?",
    )?;
    let filas = consulta.query_map([desde], |f| {
        Ok((
            f.get::<_, String>(0)?,
            f.get::<_, String>(1)?,
            f.get::<_, String>(2)?,
            f.get::<_, String>(3)?,
            f.get::<_, String>(4)?,
            f.get::<_, String>(5)?,
        ))
    })?;
    for fila in filas {
        let (id, tema, comision, titulo, autor, materia) = fila?;
        nuevas.push(Nueva {
            clave: format!("foro:{id}"),
            tipo: Tipo::Docente,
            titulo: format!("{autor}, en el foro"),
            cuerpo: format!("{titulo}. {materia}."),
            enlace: Some(format!("/forov2/mensajes/comision/{comision}/tema/{tema}")),
            materia: Some(materia),
        });
    }
    Ok(nuevas)
}

fn correcciones(base: &Connection, desde: &str) -> rusqlite::Result<Vec<Nueva>> {
    let mut consulta = base.prepare(
        "SELECT p.id, p.comision_id, p.nombre, p.estado, p.nota, c.nombre
         FROM practicas p JOIN comisiones c ON c.id = p.comision_id
         WHERE p.id <> '0' AND p.correccion IS NOT NULL AND p.cambio_el >= ? AND p.cambio_el > p.visto_el",
    )?;
    let filas = consulta.query_map([desde], |f| {
        Ok((
            f.get::<_, String>(0)?,
            f.get::<_, String>(1)?,
            f.get::<_, String>(2)?,
            f.get::<_, Option<String>>(3)?,
            f.get::<_, Option<String>>(4)?,
            f.get::<_, String>(5)?,
        ))
    })?;
    filas
        .map(|fila| {
            let (id, comision, nombre, estado, nota, materia) = fila?;
            let partes: Vec<String> = [estado.clone().filter(|e| !e.is_empty()), nota.as_ref().filter(|n| !n.is_empty()).map(|n| format!("nota {n}"))]
                .into_iter()
                .flatten()
                .collect();
            Ok(Nueva {
                clave: format!("correccion:{comision}:{id}:{}:{}", estado.unwrap_or_default(), nota.unwrap_or_default()),
                tipo: Tipo::Correccion,
                titulo: if partes.is_empty() { format!("Corrección de {nombre}") } else { format!("{nombre}: {}", partes.join(", ")) },
                cuerpo: format!("{materia}."),
                enlace: Some(format!("/portafolio/entregas/comision/{comision}/id/{id}")),
                materia: Some(materia),
            })
        })
        .collect()
}

fn titulo_de_la_entrega(titulo: &str, vence: DateTime<Local>, ahora: DateTime<Local>) -> String {
    let quedan = (vence - ahora).num_milliseconds();
    if quedan <= 3 * HORA {
        let horas = quedan / HORA;
        return match horas {
            1 => format!("Quedan 1 hora: {titulo}"),
            h if h >= 1 => format!("Quedan {h} horas: {titulo}"),
            _ => format!("Quedan {} minutos: {titulo}", ((quedan as f64 / MINUTO as f64).round() as i64).max(1)),
        };
    }
    let dias = (medianoche(vence.date_naive()) - medianoche(ahora.date_naive())).num_milliseconds() as f64 / DIA as f64;
    match dias.round() as i64 {
        0 => format!("Hoy cierra {titulo}"),
        1 => format!("Mañana cierra {titulo}"),
        dias => format!("Faltan {dias} días: {titulo}"),
    }
}

/// `aaaa-mm-ddThh:mm` en hora local, como `localStamp`.
pub(super) fn sello_local(momento: DateTime<Local>) -> String {
    momento.format("%Y-%m-%dT%H:%M").to_string()
}

/// `aaaa-mm-ddThh:mm[:ss]` (o solo la fecha) en hora local. `None` si no es una fecha.
fn leer_hora_local(sello: &str) -> Option<DateTime<Local>> {
    let (dia, hora) = sello.split_once('T').unwrap_or((sello, "00:00"));
    let fecha = NaiveDate::parse_from_str(dia, "%Y-%m-%d").ok()?;
    let mut partes = hora.split(':');
    let horas: u32 = partes.next()?.parse().ok()?;
    let minutos: u32 = partes.next().unwrap_or("0").parse().ok()?;
    Local.from_local_datetime(&fecha.and_hms_opt(horas, minutos, 0)?).earliest()
}

/// ¿Empieza con `aaaa-mm-dd`? El vencimiento puede ser cualquier texto de MIeL: se mira sin cortar letras.
fn empieza_con_fecha(texto: &str) -> bool {
    texto.get(..10).is_some_and(|dia| NaiveDate::parse_from_str(dia, "%Y-%m-%d").is_ok())
}

/// "16/10".
fn dia_y_mes(fecha: DateTime<Local>) -> String {
    format!("{:02}/{:02}", fecha.day(), fecha.month())
}

/// "15/10 23:30".
fn fecha_corta(fecha: DateTime<Local>) -> String {
    format!("{} {:02}:{:02}", dia_y_mes(fecha), fecha.hour(), fecha.minute())
}

/// "jueves 16/10 a las 23:59".
fn fecha_larga(fecha: DateTime<Local>) -> String {
    let dia = DIAS_DE_LA_SEMANA[fecha.weekday().num_days_from_sunday() as usize];
    format!("{dia} {} a las {:02}:{:02}", dia_y_mes(fecha), fecha.hour(), fecha.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_vencimiento_que_no_es_fecha_no_rompe_aunque_tenga_acentos() {
        assert!(empieza_con_fecha("2026-10-20T23:59"));
        assert!(empieza_con_fecha("2026-10-20"));
        // La "í" ocupa los bytes 9 y 10: cortar en el 10 la partiría.
        assert!(!empieza_con_fecha("Último día"));
        assert!(!empieza_con_fecha("Sin fecha"));
        assert!(!empieza_con_fecha(""));
    }
}
