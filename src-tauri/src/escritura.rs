//! Los formularios para escribirle a MIeL: responder un mensaje recibido y redactar uno nuevo. Salen como
//! los manda Chrome desde la página, en `multipart/form-data` y con el campo del archivo vacío, porque en esta
//! etapa no hay adjuntos.

use base64::prelude::*;

use crate::paginas::{Destinatario, Respuesta};
use crate::subida::{self, ArchivoSubido, Subida};
use crate::vuelta::Azar;

/// El formulario "Responder" de un mensaje abierto, solo a quien lo escribió.
pub fn respuesta(respuesta: &Respuesta, texto: &str, azar: &mut Azar) -> Subida {
    let Destinatario { tipo, id } = &respuesta.destinatario;
    let campos = [
        ("respondeA", respuesta.responde_a.as_str()),
        ("responderATodos", "0"),
        ("destinatarios", ""),
        (&format!("{tipo}[]"), id.as_str()),
        ("texto", &texto_para_miel(texto)),
    ];
    subida::armar(campos.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), sin_archivo(), azar)
}

/// El formulario de Redactar, a un docente o a todos. En la página, `adjuntoReenvio` va después del archivo;
/// acá va antes, porque la subida deja el archivo al final, y MIeL lee los campos por su nombre.
pub fn mensaje_nuevo(destinatario: &Destinatario, asunto: &str, texto: &str, azar: &mut Azar) -> Subida {
    let campos = [
        ("borrador", "0"),
        ("destinatarios", ""),
        (&format!("{}[]", destinatario.tipo), destinatario.id.as_str()),
        ("asunto", asunto.trim()),
        ("texto", &texto_para_miel(texto)),
        ("adjuntoReenvio", ""),
    ];
    subida::armar(campos.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), sin_archivo(), azar)
}

/// Sin archivo elegido, Chrome manda igual el campo, con el nombre vacío y sin bytes.
fn sin_archivo() -> ArchivoSubido {
    ArchivoSubido { campo: "archivo".into(), nombre: String::new(), datos: vec![] }
}

/// MIeL espera el texto del editor de la página (TinyMCE) en HTML y pasado a base64.
fn texto_para_miel(texto: &str) -> String {
    BASE64_STANDARD.encode(texto_en_html(texto))
}

/// Un párrafo por renglón, como lo arma el editor al apretar Enter, y un renglón vacío como párrafo vacío.
/// Las tildes y cualquier otro carácter fuera de ASCII van como `&#número;`, como el editor las pasa a
/// entidades: así el base64 no depende de cómo decodifica MIeL los bytes.
pub fn texto_en_html(texto: &str) -> String {
    texto
        .trim()
        .lines()
        .map(|renglon| match renglon.trim_end() {
            "" => "<p>&nbsp;</p>".to_string(),
            renglon => format!("<p>{}</p>", escapar(renglon)),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn escapar(renglon: &str) -> String {
    let mut html = String::with_capacity(renglon.len());
    for c in renglon.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            c if c.is_ascii() => html.push(c),
            c => html.push_str(&format!("&#{};", u32::from(c))),
        }
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fijo() -> Azar {
        Box::new(|| 0.0)
    }

    fn campos(subida: &Subida) -> Vec<(&str, &str)> {
        subida.campos.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect()
    }

    fn html(base64: &str) -> String {
        String::from_utf8(BASE64_STANDARD.decode(base64).unwrap()).unwrap()
    }

    #[test]
    fn la_respuesta_va_solo_a_quien_escribio_con_el_numero_del_mensaje() {
        let a_responder = Respuesta {
            responde_a: "70002".into(),
            destinatario: Destinatario { tipo: "tutor".into(), id: "501".into() },
        };

        let subida = respuesta(&a_responder, "Gracias, Ana.", &mut fijo());

        let campos = campos(&subida);
        assert_eq!(
            campos[..4],
            [("respondeA", "70002"), ("responderATodos", "0"), ("destinatarios", ""), ("tutor[]", "501")]
        );
        assert_eq!(campos[4].0, "texto");
        assert_eq!(html(campos[4].1), "<p>Gracias, Ana.</p>");
        assert_eq!(campos.len(), 5);
    }

    #[test]
    fn el_mensaje_nuevo_lleva_el_destinatario_el_asunto_y_no_es_borrador() {
        let todos = Destinatario { tipo: "tutores".into(), id: "0".into() };

        let subida = mensaje_nuevo(&todos, "  Consulta  ", "Hola.", &mut fijo());

        let campos = campos(&subida);
        assert_eq!(campos[..4], [("borrador", "0"), ("destinatarios", ""), ("tutores[]", "0"), ("asunto", "Consulta")]);
        assert_eq!((campos[4].0, html(campos[4].1).as_str()), ("texto", "<p>Hola.</p>"));
        assert_eq!(campos[5], ("adjuntoReenvio", ""));
    }

    #[test]
    fn sale_con_el_campo_del_archivo_vacio_como_lo_manda_chrome_sin_archivo() {
        let todos = Destinatario { tipo: "tutores".into(), id: "0".into() };
        let cuerpo = String::from_utf8(subida::cuerpo(&mensaje_nuevo(&todos, "A", "B", &mut fijo()))).unwrap();

        let vacio = "Content-Disposition: form-data; name=\"archivo\"; filename=\"\"\r\nContent-Type: application/octet-stream\r\n\r\n\r\n";
        assert!(cuerpo.contains(vacio), "{cuerpo}");
    }

    #[test]
    fn cada_renglon_es_un_parrafo_y_los_vacios_quedan_como_parrafos_vacios() {
        assert_eq!(texto_en_html("\n Hola, Ana.\r\n\r\n¿Se puede?  \nGracias.\n\n"), "<p>Hola, Ana.</p>\n<p>&nbsp;</p>\n<p>&#191;Se puede?</p>\n<p>Gracias.</p>");
    }

    #[test]
    fn el_html_y_lo_que_no_es_ascii_van_escapados() {
        assert_eq!(texto_en_html("a < b && c > d"), "<p>a &lt; b &amp;&amp; c &gt; d</p>");
        assert_eq!(texto_en_html("Peña, ñandú 😀"), "<p>Pe&#241;a, &#241;and&#250; &#128512;</p>");
    }
}
