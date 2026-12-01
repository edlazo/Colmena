//! Lo que llega de la ventana para entregar, revisado como `registerEntregasIpc` (`src/main/entregas-ipc.ts`).
//! Solo la forma: si el docente y el grupo están en el formulario, y el archivo, lo revisan las entregas.
//!
//! El archivo llega como cuerpo del comando, y el pedido, la confirmación y el nombre del archivo como cabeceras,
//! que solo aceptan ASCII: la ventana los manda con `encodeURIComponent`.

use percent_encoding::percent_decode_str;
use serde_json::Value;
use tauri::http::HeaderMap;

use super::{EnvioDeEntrega, PedidoDeEntrega, MAX_BYTES, MAX_MENSAJE, MUY_GRANDE};
use crate::materias::es_id_de_miel;

/// El largo máximo del nombre de un archivo en Windows, contado en UTF-16.
const LARGO_DEL_NOMBRE: usize = 255;

/// Un número de MIeL: una comisión, una práctica o un docente.
pub fn id_valido(valor: &Value) -> Result<String, String> {
    match valor.as_str() {
        Some(id) if es_id_de_miel(id) => Ok(id.to_string()),
        _ => Err("Número inválido".into()),
    }
}

/// Revisa en el mismo orden que Electron, así el primer error es el mismo.
pub fn pedido_valido(valor: &Value) -> Result<PedidoDeEntrega, String> {
    let Some(p) = valor.as_object() else { return Err("Pedido inválido".into()) };
    let campo = |nombre| p.get(nombre).unwrap_or(&Value::Null);
    let grupo = match p.get("grupo") {
        Some(Value::Null) => None,
        Some(Value::String(grupo)) if es_id_de_miel(grupo) => Some(grupo.clone()),
        _ => return Err("Grupo inválido".into()),
    };
    let mensaje = match campo("mensaje") {
        Value::String(mensaje) if mensaje.encode_utf16().count() <= MAX_MENSAJE => mensaje.clone(),
        _ => return Err("Mensaje inválido".into()),
    };
    Ok(PedidoDeEntrega {
        comision_id: id_valido(campo("comisionId"))?,
        practica_id: id_valido(campo("practicaId"))?,
        docente: id_valido(campo("docente"))?,
        grupo,
        mensaje,
    })
}

pub fn envio_valido(valor: &Value) -> Result<EnvioDeEntrega, String> {
    let invalido = || "Envío inválido".to_string();
    let token = valor.get("token").and_then(Value::as_str).filter(|t| t.len() == 36 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-'));
    let simulada = valor.get("simulada").and_then(Value::as_bool);
    match (token, simulada) {
        (Some(token), Some(simulada)) => Ok(EnvioDeEntrega { token: token.to_string(), simulada }),
        _ => Err(invalido()),
    }
}

/// El nombre del archivo elegido: no vacío, que entre en Windows y sin carpetas ni caracteres de control. No sirve
/// como ruta: deja pasar `..` y lo que Windows no acepta. Solo va en el `filename` del formulario.
pub fn nombre_valido(nombre: &str) -> Result<String, String> {
    let largo = nombre.encode_utf16().count();
    let raro = |c: char| c.is_control() || c == '/' || c == '\\';
    if largo == 0 || largo > LARGO_DEL_NOMBRE || nombre.chars().any(raro) {
        return Err("Archivo inválido".into());
    }
    Ok(nombre.to_string())
}

/// El archivo que llega como cuerpo del comando. El tamaño se mira antes de copiarlo.
pub fn archivo_valido(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_BYTES {
        return Err(MUY_GRANDE.into());
    }
    Ok(bytes.to_vec())
}

/// El texto de una cabecera que la ventana mandó con `encodeURIComponent`.
pub fn de_la_cabecera(cabeceras: &HeaderMap, nombre: &str, error: &str) -> Result<String, String> {
    let valor = cabeceras.get(nombre).and_then(|v| v.to_str().ok()).ok_or_else(|| error.to_string())?;
    percent_decode_str(valor).decode_utf8().map(|texto| texto.into_owned()).map_err(|_| error.to_string())
}

/// Un JSON de una cabecera.
pub fn json_de_la_cabecera(cabeceras: &HeaderMap, nombre: &str, error: &str) -> Result<Value, String> {
    serde_json::from_str(&de_la_cabecera(cabeceras, nombre, error)?).map_err(|_| error.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn pedido() -> Value {
        json!({ "comisionId": "1001", "practicaId": "90001", "docente": "0", "grupo": null, "mensaje": "Va." })
    }

    fn con(cambio: (&str, Value)) -> Value {
        let mut pedido = pedido();
        pedido[cambio.0] = cambio.1;
        pedido
    }

    #[test]
    fn el_pedido_se_revisa_campo_por_campo_como_en_electron() {
        let esperado = PedidoDeEntrega { comision_id: "1001".into(), practica_id: "90001".into(), docente: "0".into(), grupo: None, mensaje: "Va.".into() };
        assert_eq!(pedido_valido(&pedido()), Ok(esperado));
        assert_eq!(pedido_valido(&con(("grupo", json!("7003")))).unwrap().grupo, Some("7003".into()));

        assert_eq!(pedido_valido(&json!("pedido")), Err("Pedido inválido".into()));
        let casos = [
            (("grupo", json!(7003)), "Grupo inválido"),
            (("grupo", json!("grupo 3")), "Grupo inválido"),
            (("mensaje", json!(null)), "Mensaje inválido"),
            (("mensaje", json!("x".repeat(MAX_MENSAJE + 1))), "Mensaje inválido"),
            (("comisionId", json!("../1001")), "Número inválido"),
            (("practicaId", json!(90001)), "Número inválido"),
            (("docente", json!("")), "Número inválido"),
        ];
        for (cambio, error) in casos {
            let campo = cambio.0;
            assert_eq!(pedido_valido(&con(cambio)), Err(error.to_string()), "{campo}");
        }
        // Sin grupo no es lo mismo que con el grupo en `null`.
        let mut sin_grupo = pedido();
        sin_grupo.as_object_mut().unwrap().remove("grupo");
        assert_eq!(pedido_valido(&sin_grupo), Err("Grupo inválido".into()));
        // El mensaje se cuenta como en JavaScript.
        assert!(pedido_valido(&con(("mensaje", json!("é".repeat(MAX_MENSAJE))))).is_ok());
    }

    #[test]
    fn la_confirmacion_trae_un_numero_de_uuid_y_si_se_vio_el_modo_simulacion() {
        let token = "0f8e5c1a-3b2d-4c6e-9a7b-1d2e3f4a5b6c";
        assert_eq!(envio_valido(&json!({ "token": token, "simulada": true })), Ok(EnvioDeEntrega { token: token.into(), simulada: true }));
        for invalido in [json!({ "token": "corto", "simulada": true }), json!({ "token": token.to_uppercase(), "simulada": true }), json!({ "token": token, "simulada": "no" }), json!(null)] {
            assert_eq!(envio_valido(&invalido), Err("Envío inválido".into()), "{invalido}");
        }
    }

    #[test]
    fn el_nombre_del_archivo_no_puede_traer_carpetas_ni_ser_vacio_o_larguisimo() {
        assert_eq!(nombre_valido("TP 1 – Pérez.pdf"), Ok("TP 1 – Pérez.pdf".into()));
        for invalido in ["", "../tp.pdf", "C:\\tp.pdf", "tp\n.pdf", &"a".repeat(256)] {
            assert_eq!(nombre_valido(invalido), Err("Archivo inválido".into()), "{invalido:?}");
        }
    }

    #[test]
    fn un_archivo_de_mas_de_40_mb_se_rechaza_sin_copiarlo() {
        assert_eq!(archivo_valido(b"tp").unwrap(), b"tp");
        assert_eq!(archivo_valido(&vec![0; MAX_BYTES + 1]), Err(MUY_GRANDE.to_string()));
    }

    #[test]
    fn las_cabeceras_llegan_con_encode_uri_component() {
        let mut cabeceras = HeaderMap::new();
        cabeceras.insert("archivo", "TP%201%20%E2%80%93%20P%C3%A9rez.pdf".parse().unwrap());
        cabeceras.insert("pedido", "%7B%22a%22%3A1%7D".parse().unwrap());
        cabeceras.insert("roto", "%FF".parse().unwrap());
        assert_eq!(de_la_cabecera(&cabeceras, "archivo", "Archivo inválido"), Ok("TP 1 – Pérez.pdf".into()));
        assert_eq!(json_de_la_cabecera(&cabeceras, "pedido", "Pedido inválido"), Ok(json!({ "a": 1 })));
        assert_eq!(de_la_cabecera(&cabeceras, "roto", "Archivo inválido"), Err("Archivo inválido".into()));
        assert_eq!(de_la_cabecera(&cabeceras, "falta", "Envío inválido"), Err("Envío inválido".into()));
    }
}
