//! Los plazos que aparecen en los textos de MIeL, como `src/core/reminders/dates.ts`: reglas locales, sin
//! servicios externos. Una frase cuenta si habla de una entrega o un examen (o de una prórroga) y trae una
//! fecha escrita como 17/10, 17/10/2026 o 17 de octubre.
//!
//! Las expresiones son las de Electron. Las dos que miran lo que viene antes o después (la hora y el corte de
//! frases) usan `fancy-regex`, porque `regex` no tiene esa función.

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use regex::{Captures, Regex};

/// Un plazo encontrado en un texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plazo {
    /// `aaaa-mm-ddThh:mm`; sin hora en el texto, 23:59.
    pub vence: String,
    /// La frase donde apareció, para mostrarla junto al recordatorio.
    pub frase: String,
    /// La frase habla de una entrega o un examen.
    pub plazo: bool,
    /// La frase anuncia un cambio de fecha (prórroga, se posterga, pasa al...).
    pub prorroga: bool,
    /// En una prórroga con dos fechas, la fecha de antes (`aaaa-mm-dd`).
    pub anterior: Option<String>,
}

const MESES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

// `(?-u:\b)` es el borde de palabra de JavaScript, que solo cuenta letras y números del ASCII.
static PLAZO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)entreg|vence|vencimiento|fecha l[ií]mite|plazo|hasta el|parcial|recuperatorio|examen|evaluaci[oó]n|final(?-u:\b)|cierre|(?-u:\b)tps?(?-u:\b)|trabajo pr[aá]ctico").unwrap()
});
static PRORROGA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)pr[oó]rroga|se extiende|se posterga|posterga|pasa (?:al|para el)|se corre|nueva fecha|se reprograma").unwrap()
});
static FECHA: LazyLock<Regex> = LazyLock::new(|| {
    let meses = MESES.join("|");
    Regex::new(&format!(r"(?i)(?-u:\b)([0-9]{{1,2}})(?:/([0-9]{{1,2}})(?:/([0-9]{{2}}|[0-9]{{4}}))?|\s+de\s+({meses}|setiembre)(?:\s+de\s+([0-9]{{4}}))?)(?-u:\b)")).unwrap()
});
// fancy-regex no acepta `(?-u:\b)`: antes de un número, el borde es que lo anterior no sea letra ni número del ASCII.
static HORA: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?i)(?<![A-Za-z0-9_])([0-9]{1,2})(?:[:.]([0-9]{2})\s*(?:hs?\.?|horas)?|\s*(?:hs?\.?|horas))(?![0-9/])").unwrap()
});
static CORTE_DE_FRASE: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| fancy_regex::Regex::new(r"\n+|(?<=[.!?])\s+(?=[A-ZÁÉÍÓÚÑ¿¡])").unwrap());

/// ¿El texto habla de una entrega o un examen? Sirve también para los nombres de los eventos.
pub fn menciona_un_plazo(texto: &str) -> bool {
    PLAZO.is_match(texto)
}

/// Plazos que aparecen en `texto`. `escrito` es cuándo se escribió el texto, como lo guarda la base: sirve
/// para deducir el año de las fechas que no lo dicen.
pub fn buscar_plazos(texto: &str, escrito: &str) -> Vec<Plazo> {
    let escrito = fecha_escrita(escrito);
    let mut encontrados = vec![];
    for frase in frases(texto) {
        let plazo = PLAZO.is_match(&frase);
        let prorroga = PRORROGA.is_match(&frase);
        if !plazo && !prorroga {
            continue;
        }
        let dias: Vec<String> = FECHA.captures_iter(&frase).filter_map(|fecha| dia(&fecha, escrito)).collect();
        let (Some(primero), Some(ultimo)) = (dias.first(), dias.last()) else { continue };
        // En "pasa del 16/10 al 17/10" vale la última fecha; la primera es la de antes.
        let dia = if prorroga { ultimo } else { primero };
        encontrados.push(Plazo {
            vence: format!("{dia}T{}", hora(&frase)),
            anterior: (prorroga && dias.len() > 1).then(|| primero.clone()),
            frase,
            plazo,
            prorroga,
        });
    }
    encontrados
}

/// Como `new Date(texto)` de JavaScript: una fecha sola es la medianoche UTC; con hora y sin zona, la hora
/// local. `None` si no es una fecha.
fn fecha_escrita(texto: &str) -> Option<DateTime<Local>> {
    if let Ok(dia) = NaiveDate::parse_from_str(texto, "%Y-%m-%d") {
        return Some(Utc.from_utc_datetime(&dia.and_hms_opt(0, 0, 0)?).with_timezone(&Local));
    }
    if let Ok(con_zona) = DateTime::parse_from_rfc3339(texto) {
        return Some(con_zona.with_timezone(&Local));
    }
    let local = NaiveDateTime::parse_from_str(texto, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(texto, "%Y-%m-%dT%H:%M"))
        .ok()?;
    Local.from_local_datetime(&local).earliest()
}

fn frases(texto: &str) -> Vec<String> {
    let mut frases = vec![];
    let mut desde = 0;
    for corte in CORTE_DE_FRASE.find_iter(texto).filter_map(Result::ok) {
        frases.push(&texto[desde..corte.start()]);
        desde = corte.end();
    }
    frases.push(&texto[desde..]);
    // Como `trim()` de JavaScript, que también saca el BOM.
    frases.into_iter().map(|f| f.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')).filter(|f| !f.is_empty()).map(str::to_string).collect()
}

/// La fecha de una coincidencia como `aaaa-mm-dd`, o `None` si no existe.
fn dia(fecha: &Captures, escrito: Option<DateTime<Local>>) -> Option<String> {
    let numero = |i: usize| fecha.get(i).and_then(|m| m.as_str().parse::<i64>().ok());
    let dia = numero(1)?;
    let mes = match fecha.get(4) {
        Some(nombre) => {
            let nombre = nombre.as_str().to_lowercase().replace("setiembre", "septiembre");
            MESES.iter().position(|m| *m == nombre)? as i64 + 1
        }
        None => numero(2)?,
    };
    let anio_escrito = fecha.get(3).or_else(|| fecha.get(5)).map(|m| m.as_str());
    if !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    let mut anio = match anio_escrito {
        Some(texto) if texto.len() == 2 => format!("20{texto}").parse().ok()?,
        Some(texto) => texto.parse().ok()?,
        None => escrito?.year() as i64,
    };
    // Sin año: si la fecha quedó más de un mes antes de cuando se escribió, es del año siguiente.
    if anio_escrito.is_none() {
        let escrito = escrito?;
        let medianoche = Local.from_local_datetime(&desbordada(anio, mes, dia)?.and_hms_opt(0, 0, 0)?).earliest()?;
        if medianoche < escrito - Duration::days(30) {
            anio += 1;
        }
    }
    // El 31/02 y parecidos no existen.
    let fecha = NaiveDate::from_ymd_opt(anio as i32, mes as u32, dia as u32)?;
    Some(fecha.format("%Y-%m-%d").to_string())
}

/// Como `new Date(año, mes - 1, día)`: un día que no existe pasa al mes siguiente (el 31/04 es el 1/05).
fn desbordada(anio: i64, mes: i64, dia: i64) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(anio as i32, mes as u32, 1)?.checked_add_signed(Duration::days(dia - 1))
}

/// La hora de la frase, o 23:59 si no dice. Se busca fuera de las fechas, para no tomar "17/10" como las 17:10.
fn hora(frase: &str) -> String {
    let sin_fechas = FECHA.replace_all(frase, " ");
    let Some(hora) = HORA.captures(&sin_fechas).ok().flatten() else { return "23:59".into() };
    let horas: u32 = hora.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(99);
    let minutos: u32 = hora.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    if horas <= 23 && minutos <= 59 { format!("{horas:02}:{minutos:02}") } else { "23:59".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEPTIEMBRE_28: &str = "2026-09-28T18:30:00";

    fn vence_de(texto: &str, escrito: &str) -> Vec<String> {
        buscar_plazos(texto, escrito).into_iter().map(|p| p.vence).collect()
    }

    /// Los casos de `tests/dates.test.ts`.
    #[test]
    fn encuentra_la_entrega_con_fecha_y_hora() {
        let texto = "Hola a todos.\n\nLes recuerdo que la entrega del TP 1 es el viernes 17/10 hasta las 23:59.";
        assert_eq!(
            buscar_plazos(texto, SEPTIEMBRE_28),
            [Plazo {
                vence: "2026-10-17T23:59".into(),
                frase: "Les recuerdo que la entrega del TP 1 es el viernes 17/10 hasta las 23:59.".into(),
                plazo: true,
                prorroga: false,
                anterior: None,
            }]
        );
    }

    #[test]
    fn lee_las_fechas_y_las_horas_como_las_escribe_un_docente() {
        let casos = [
            ("El parcial es el 24/10 a las 18 hs.", "2026-10-24T18:00"),
            ("El parcial es el 24/10 a las 18:30.", "2026-10-24T18:30"),
            ("Fecha límite: 3/11/2026.", "2026-11-03T23:59"),
            ("El recuperatorio es el 3/11/26.", "2026-11-03T23:59"),
            ("La entrega vence el 5 de noviembre.", "2026-11-05T23:59"),
            ("El final es el 2 de diciembre de 2026 a las 9 hs.", "2026-12-02T09:00"),
            ("El examen es el 30 de setiembre.", "2026-09-30T23:59"),
        ];
        for (texto, vence) in casos {
            assert_eq!(vence_de(texto, SEPTIEMBRE_28), [vence], "{texto}");
        }
    }

    #[test]
    fn sin_anio_una_fecha_que_paso_hace_mas_de_un_mes_es_del_anio_siguiente() {
        assert_eq!(vence_de("El final es el 20/2.", "2026-12-10T00:00:00"), ["2027-02-20T23:59"]);
        assert_eq!(vence_de("La entrega era el 5/12.", "2026-12-10T00:00:00"), ["2026-12-05T23:59"]);
    }

    #[test]
    fn ignora_las_frases_con_fecha_que_no_hablan_de_entregas_ni_examenes() {
        assert!(vence_de("El martes 13/10 hay paro docente.\nNos conectamos por Teams.", SEPTIEMBRE_28).is_empty());
    }

    #[test]
    fn ignora_fechas_imposibles() {
        assert!(vence_de("La entrega es el 31/2.", SEPTIEMBRE_28).is_empty());
        assert!(vence_de("La entrega es el 45/10.", SEPTIEMBRE_28).is_empty());
    }

    #[test]
    fn detecta_una_prorroga_y_se_queda_con_la_fecha_nueva() {
        let texto = "Hay prórroga: el TP pasa del 17/10 al 24/10.";
        assert_eq!(
            buscar_plazos(texto, SEPTIEMBRE_28),
            [Plazo { vence: "2026-10-24T23:59".into(), frase: texto.into(), plazo: true, prorroga: true, anterior: Some("2026-10-17".into()) }]
        );
    }

    #[test]
    fn una_prorroga_con_una_sola_fecha_no_dice_cual_era_la_anterior() {
        let plazo = &buscar_plazos("Se extiende la entrega hasta el 24/10.", SEPTIEMBRE_28)[0];
        assert_eq!((plazo.vence.as_str(), plazo.prorroga, &plazo.anterior), ("2026-10-24T23:59", true, &None));
    }

    #[test]
    fn una_frase_por_plazo_aunque_el_texto_tenga_varios() {
        let texto = "La entrega del TP 1 es el 17/10. El parcial es el 24/10.";
        assert_eq!(vence_de(texto, SEPTIEMBRE_28), ["2026-10-17T23:59", "2026-10-24T23:59"]);
    }

    #[test]
    fn la_hora_no_se_toma_si_sigue_un_numero_o_una_barra() {
        assert_eq!(vence_de("La entrega es el 24/10 a las 10:305.", SEPTIEMBRE_28), ["2026-10-24T23:59"]);
    }

    #[test]
    fn una_fecha_sola_se_lee_como_medianoche_utc_igual_que_new_date() {
        let escrito = fecha_escrita("2026-10-10").unwrap();
        assert_eq!(escrito.with_timezone(&Utc).format("%Y-%m-%dT%H:%M").to_string(), "2026-10-10T00:00");
        assert_eq!(fecha_escrita("ayer"), None);
    }
}
