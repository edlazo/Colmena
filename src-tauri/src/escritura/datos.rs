//! Lo que llega de la ventana para escribirle a MIeL, revisado antes de usarlo. Solo la forma: si la comisión se
//! sigue y si el destinatario es docente, lo revisa `Escritura` contra la base y contra MIeL.

use serde_json::Value;

use super::{PedidoDeMensaje, PedidoDeRespuesta, MAX_ASUNTO, MAX_TEXTO};
use crate::entregas::datos::id_valido;
use crate::paginas::Destinatario;

pub fn respuesta_valida(valor: &Value) -> Result<PedidoDeRespuesta, String> {
    let Some(p) = valor.as_object() else { return Err("Pedido inválido".into()) };
    let campo = |nombre| p.get(nombre).unwrap_or(&Value::Null);
    Ok(PedidoDeRespuesta {
        comision_id: id_valido(campo("comisionId"))?,
        mensaje_id: id_valido(campo("mensajeId"))?,
        texto: texto_valido(campo("texto"))?,
        mandar_igual: mandar_igual_valido(campo("mandarIgual"))?,
    })
}

pub fn mensaje_valido(valor: &Value) -> Result<PedidoDeMensaje, String> {
    let Some(p) = valor.as_object() else { return Err("Pedido inválido".into()) };
    let campo = |nombre| p.get(nombre).unwrap_or(&Value::Null);
    Ok(PedidoDeMensaje {
        comision_id: id_valido(campo("comisionId"))?,
        destinatario: destinatario_valido(campo("destinatario"))?,
        asunto: asunto_valido(campo("asunto"))?,
        texto: texto_valido(campo("texto"))?,
        mandar_igual: mandar_igual_valido(campo("mandarIgual"))?,
    })
}

/// Si falta, no: solo la ventana lo pide, cuando la persona eligió mandarlo igual.
fn mandar_igual_valido(valor: &Value) -> Result<bool, String> {
    match valor {
        Value::Null => Ok(false),
        Value::Bool(si) => Ok(*si),
        _ => Err("Pedido inválido".into()),
    }
}

/// El número de cada confirmación de la ventana, un UUID: la misma confirmación sale una sola vez.
pub fn token_valido(valor: &Value) -> Result<String, String> {
    match valor.as_str() {
        Some(token) if token.len() == 36 && token.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-') => Ok(token.into()),
        _ => Err("Confirmación inválida".into()),
    }
}

/// Un docente (`tutor`) o todos los docentes (`tutores`, siempre con 0). Nunca alumnos ni grupos.
fn destinatario_valido(valor: &Value) -> Result<Destinatario, String> {
    let invalido = || "Destinatario inválido".to_string();
    let tipo = valor.get("tipo").and_then(Value::as_str).ok_or_else(invalido)?;
    let id = id_valido(valor.get("id").unwrap_or(&Value::Null)).map_err(|_| invalido())?;
    match (tipo, id.as_str()) {
        ("tutores", "0") => Ok(Destinatario { tipo: tipo.into(), id }),
        ("tutor", id) if id != "0" => Ok(Destinatario { tipo: tipo.into(), id: id.into() }),
        _ => Err(invalido()),
    }
}

/// Con algo escrito y sin pasar el largo máximo, contado como en JavaScript.
fn texto_valido(valor: &Value) -> Result<String, String> {
    match valor.as_str() {
        Some(texto) if !texto.trim().is_empty() && texto.encode_utf16().count() <= MAX_TEXTO => Ok(texto.to_string()),
        _ => Err("Texto inválido".into()),
    }
}

/// En un renglón, con algo escrito y sin pasar el largo máximo.
fn asunto_valido(valor: &Value) -> Result<String, String> {
    match valor.as_str() {
        Some(asunto) if !asunto.trim().is_empty() && asunto.encode_utf16().count() <= MAX_ASUNTO && !asunto.chars().any(char::is_control) => {
            Ok(asunto.to_string())
        }
        _ => Err("Asunto inválido".into()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn mensaje() -> Value {
        json!({ "comisionId": "1001", "destinatario": { "tipo": "tutor", "id": "501" }, "asunto": "Consulta", "texto": "Hola." })
    }

    fn con(cambio: (&str, Value)) -> Value {
        let mut pedido = mensaje();
        pedido[cambio.0] = cambio.1;
        pedido
    }

    #[test]
    fn la_respuesta_trae_la_comision_el_mensaje_y_el_texto() {
        let esperada = PedidoDeRespuesta { comision_id: "1001".into(), mensaje_id: "70002".into(), texto: "Gracias.".into(), mandar_igual: false };
        assert_eq!(respuesta_valida(&json!({ "comisionId": "1001", "mensajeId": "70002", "texto": "Gracias." })), Ok(esperada));

        assert_eq!(respuesta_valida(&json!(["1001"])), Err("Pedido inválido".into()));
        assert_eq!(respuesta_valida(&json!({ "comisionId": "1001", "mensajeId": "../7", "texto": "a" })), Err("Número inválido".into()));
        assert_eq!(respuesta_valida(&json!({ "comisionId": "1001", "mensajeId": "7" })), Err("Texto inválido".into()));
    }

    #[test]
    fn el_mensaje_nuevo_se_revisa_campo_por_campo() {
        let esperado = PedidoDeMensaje {
            comision_id: "1001".into(),
            destinatario: Destinatario { tipo: "tutor".into(), id: "501".into() },
            asunto: "Consulta".into(),
            texto: "Hola.".into(),
            mandar_igual: false,
        };
        assert_eq!(mensaje_valido(&mensaje()), Ok(esperado));
        let a_todos = con(("destinatario", json!({ "tipo": "tutores", "id": "0" })));
        assert_eq!(mensaje_valido(&a_todos).unwrap().destinatario, Destinatario { tipo: "tutores".into(), id: "0".into() });

        let casos = [
            (("comisionId", json!(1001)), "Número inválido"),
            (("destinatario", json!({ "tipo": "alumno", "id": "9001" })), "Destinatario inválido"),
            (("destinatario", json!({ "tipo": "alumnos", "id": "0" })), "Destinatario inválido"),
            (("destinatario", json!({ "tipo": "tutores", "id": "501" })), "Destinatario inválido"),
            (("destinatario", json!({ "tipo": "tutor", "id": "0" })), "Destinatario inválido"),
            (("destinatario", json!({ "tipo": "tutor" })), "Destinatario inválido"),
            (("destinatario", json!("501")), "Destinatario inválido"),
            (("asunto", json!("")), "Asunto inválido"),
            (("asunto", json!("   ")), "Asunto inválido"),
            (("asunto", json!("dos\nrenglones")), "Asunto inválido"),
            (("asunto", json!("x".repeat(MAX_ASUNTO + 1))), "Asunto inválido"),
            (("texto", json!(" \n ")), "Texto inválido"),
            (("texto", json!("x".repeat(MAX_TEXTO + 1))), "Texto inválido"),
            (("texto", json!(null)), "Texto inválido"),
        ];
        for (cambio, error) in casos {
            let campo = cambio.0;
            assert_eq!(mensaje_valido(&con(cambio)), Err(error.to_string()), "{campo}");
        }
    }

    #[test]
    fn mandarlo_igual_es_aparte_y_si_falta_es_que_no() {
        assert!(!mensaje_valido(&mensaje()).unwrap().mandar_igual);
        assert!(mensaje_valido(&con(("mandarIgual", json!(true)))).unwrap().mandar_igual);
        assert!(respuesta_valida(&json!({ "comisionId": "1001", "mensajeId": "7", "texto": "a", "mandarIgual": true })).unwrap().mandar_igual);
        assert_eq!(mensaje_valido(&con(("mandarIgual", json!("true")))), Err("Pedido inválido".into()));
    }

    #[test]
    fn la_confirmacion_es_un_uuid() {
        assert_eq!(token_valido(&json!("0f8e5c1a-3b2d-4c6e-9a7b-1d2e3f4a5b6c")), Ok("0f8e5c1a-3b2d-4c6e-9a7b-1d2e3f4a5b6c".into()));
        for invalido in [json!("0F8E5C1A-3B2D-4C6E-9A7B-1D2E3F4A5B6C"), json!("1"), json!(null), json!("0f8e5c1a-3b2d-4c6e-9a7b-1d2e3f4a5b6/")] {
            assert_eq!(token_valido(&invalido), Err("Confirmación inválida".into()), "{invalido}");
        }
    }

    #[test]
    fn los_largos_se_cuentan_como_en_javascript() {
        assert!(mensaje_valido(&con(("texto", json!("é".repeat(MAX_TEXTO))))).is_ok());
        // Un emoji son dos en JavaScript.
        assert!(mensaje_valido(&con(("texto", json!("😀".repeat(MAX_TEXTO / 2 + 1))))).is_err());
        assert!(mensaje_valido(&con(("asunto", json!("ñ".repeat(MAX_ASUNTO))))).is_ok());
    }
}
