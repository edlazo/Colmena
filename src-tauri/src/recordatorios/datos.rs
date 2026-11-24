//! Lo que llega del editor de recordatorios, revisado campo por campo como `reminderData`
//! (`src/main/reminders-ipc.ts`): no se guarda nada que no sea lo esperado.

use chrono::{Local, NaiveDateTime, TimeZone};
use serde_json::Value;

use super::cambios::{Cambios, Manual};
use crate::materias::es_id_de_miel;

/// El largo máximo de cada texto, contado en UTF-16 como en Electron.
const LARGO_MAXIMO: usize = 500;

/// Los datos del editor, limpios: los textos sin espacios en los bordes y lo vacío en `None`.
#[derive(Debug, PartialEq, Eq)]
pub struct Datos {
    pub titulo: String,
    pub vence: String,
    pub comision_id: Option<String>,
    pub formato: Option<String>,
    pub notas: Option<String>,
}

impl Datos {
    pub fn nuevo(self) -> Manual {
        Manual { titulo: self.titulo, vence: self.vence, comision_id: self.comision_id, practica_id: None, formato: self.formato, notas: self.notas }
    }

    /// Como en Electron, al editar se guardan los cuatro campos: un formato o unas notas vacías se borran.
    pub fn cambios(self) -> Cambios {
        Cambios { titulo: Some(self.titulo), vence: Some(self.vence), formato: Some(self.formato), notas: Some(self.notas) }
    }
}

/// El número de un recordatorio que llega de la ventana.
pub fn id_valido(id: i64) -> Result<i64, String> {
    if id > 0 { Ok(id) } else { Err("Recordatorio inválido".to_string()) }
}

/// Revisa en el mismo orden que Electron, así el primer error es el mismo.
pub fn datos_validos(valor: &Value) -> Result<Datos, String> {
    let texto = |campo: &str, obligatorio: bool| -> Result<Option<String>, String> {
        match valor.get(campo) {
            None | Some(Value::Null) => falta(campo, obligatorio),
            Some(Value::String(texto)) if texto.is_empty() => falta(campo, obligatorio),
            Some(Value::String(texto)) if !texto.trim().is_empty() && texto.encode_utf16().count() <= LARGO_MAXIMO => Ok(Some(texto.trim().to_string())),
            Some(_) => Err(format!("Valor inválido en {campo}")),
        }
    };

    let vence = texto("vence", true)?.unwrap_or_default();
    if !es_una_fecha_que_existe(&vence) {
        return Err("Fecha inválida".to_string());
    }
    let comision_id = texto("comisionId", false)?;
    if comision_id.as_deref().is_some_and(|id| !es_id_de_miel(id)) {
        return Err("Materia inválida".to_string());
    }
    Ok(Datos {
        titulo: texto("titulo", true)?.unwrap_or_default(),
        vence,
        comision_id,
        formato: texto("formato", false)?,
        notas: texto("notas", false)?,
    })
}

fn falta(campo: &str, obligatorio: bool) -> Result<Option<String>, String> {
    if obligatorio { Err(format!("Falta {campo}")) } else { Ok(None) }
}

/// `aaaa-mm-ddThh:mm`, y que exista: el 31/02 o las 25:99 no. Una hora que no existe en la zona de la
/// PC (un cambio de horario) tampoco, como en Electron, donde la fecha se corre.
fn es_una_fecha_que_existe(texto: &str) -> bool {
    let b = texto.as_bytes();
    let formato = b.len() == 16
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 => *c == b':',
            _ => c.is_ascii_digit(),
        });
    formato
        && NaiveDateTime::parse_from_str(texto, "%Y-%m-%dT%H:%M")
            .is_ok_and(|fecha| Local.from_local_datetime(&fecha).earliest().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bien() -> Value {
        json!({ "titulo": " TP 1 ", "vence": "2026-10-21T20:00", "comisionId": "1001", "formato": "", "notas": null })
    }

    fn con(campo: &str, valor: Value) -> Value {
        let mut datos = bien();
        datos[campo] = valor;
        datos
    }

    #[test]
    fn limpia_los_textos_y_deja_en_none_lo_vacio() {
        assert_eq!(
            datos_validos(&bien()),
            Ok(Datos { titulo: "TP 1".into(), vence: "2026-10-21T20:00".into(), comision_id: Some("1001".into()), formato: None, notas: None })
        );
    }

    #[test]
    fn rechaza_lo_que_no_es_lo_esperado() {
        assert_eq!(datos_validos(&Value::Null), Err("Falta vence".into()));
        assert_eq!(datos_validos(&con("titulo", json!("  "))), Err("Valor inválido en titulo".into()));
        assert_eq!(datos_validos(&con("vence", json!("21/10/2026"))), Err("Fecha inválida".into()));
        assert_eq!(datos_validos(&con("vence", json!("2026-02-31T20:00"))), Err("Fecha inválida".into()));
        assert_eq!(datos_validos(&con("vence", json!("2026-10-21T25:99"))), Err("Fecha inválida".into()));
        assert_eq!(datos_validos(&con("vence", json!("2026-10-21T20:00:00"))), Err("Fecha inválida".into()));
        assert_eq!(datos_validos(&con("comisionId", json!("1' OR 1=1"))), Err("Materia inválida".into()));
        assert_eq!(datos_validos(&con("notas", json!("x".repeat(501)))), Err("Valor inválido en notas".into()));
        assert_eq!(datos_validos(&con("formato", json!(42))), Err("Valor inválido en formato".into()));
        assert_eq!(datos_validos(&con("titulo", Value::Null)), Err("Falta titulo".into()));
    }

    #[test]
    fn el_largo_se_cuenta_como_en_electron() {
        // 500 letras en UTF-16 entran, aunque ocupen más en UTF-8.
        assert!(datos_validos(&con("notas", json!("ñ".repeat(500)))).is_ok());
        assert!(datos_validos(&con("notas", json!("😀".repeat(251)))).is_err());
    }

    #[test]
    fn al_editar_un_formato_vacio_se_borra_y_al_crear_no_hay_practica() {
        let datos = || datos_validos(&bien()).unwrap();
        assert_eq!(datos().cambios().formato, Some(None));
        assert_eq!(datos().nuevo().practica_id, None);
    }

    #[test]
    fn el_numero_de_un_recordatorio_es_positivo() {
        assert_eq!(id_valido(3), Ok(3));
        assert_eq!(id_valido(0), Err("Recordatorio inválido".into()));
        assert_eq!(id_valido(-1), Err("Recordatorio inválido".into()));
    }
}
