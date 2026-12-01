//! El cuerpo `multipart/form-data` de una entrega, como `src/core/miel/upload.ts`: armado como lo arma
//! Chrome al enviar el formulario "Nueva entrega" de MIeL, con los campos en el orden de la página y el
//! archivo al final.

use crate::vuelta::Azar;

const LETRAS_DEL_SEPARADOR: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// El archivo de una entrega.
#[derive(Clone, PartialEq, Eq)]
pub struct ArchivoSubido {
    /// El `name` del campo del archivo en el formulario.
    pub campo: String,
    /// El nombre con el que llega a MIeL.
    pub nombre: String,
    pub datos: Vec<u8>,
}

/// Los bytes no van en los mensajes de error ni en los registros: pueden ser decenas de MB.
impl std::fmt::Debug for ArchivoSubido {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArchivoSubido").field("campo", &self.campo).field("nombre", &self.nombre).field("bytes", &self.datos.len()).finish()
    }
}

/// Un formulario con archivo, listo para salir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subida {
    pub separador: String,
    /// En el orden en que están en el formulario.
    pub campos: Vec<(String, String)>,
    pub archivo: ArchivoSubido,
}

/// `azar` elige las 16 letras del separador; en los tests, una fija.
pub fn armar(campos: Vec<(String, String)>, archivo: ArchivoSubido, azar: &mut Azar) -> Subida {
    let cola: String = (0..16)
        .map(|_| {
            let i = ((azar)() * LETRAS_DEL_SEPARADOR.len() as f64) as usize;
            char::from(LETRAS_DEL_SEPARADOR[i.min(LETRAS_DEL_SEPARADOR.len() - 1)])
        })
        .collect();
    Subida { separador: format!("----WebKitFormBoundary{cola}"), campos, archivo }
}

pub fn cuerpo(subida: &Subida) -> Vec<u8> {
    let Subida { separador, campos, archivo } = subida;
    let mut cuerpo = Vec::with_capacity(archivo.datos.len() + 1024);
    for (nombre, valor) in campos {
        // Un textarea manda sus saltos de línea como CRLF.
        let texto = valor.replace("\r\n", "\n").replace('\n', "\r\n");
        cuerpo.extend_from_slice(format!("--{separador}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{texto}\r\n", escapar(nombre)).as_bytes());
    }
    let cabeza = format!(
        "--{separador}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
        escapar(&archivo.campo),
        escapar(&archivo.nombre),
        tipo_mime(&archivo.nombre)
    );
    cuerpo.extend_from_slice(cabeza.as_bytes());
    cuerpo.extend_from_slice(&archivo.datos);
    cuerpo.extend_from_slice(format!("\r\n--{separador}--\r\n").as_bytes());
    cuerpo
}

/// Chrome cambia por su código las comillas y los saltos de línea de los nombres.
fn escapar(nombre: &str) -> String {
    nombre.replace('"', "%22").replace('\n', "%0A").replace('\r', "%0D")
}

/// Los tipos que informa Chrome en Windows para lo que se suele entregar. El resto, como binario.
pub fn tipo_mime(nombre: &str) -> &'static str {
    let extension = nombre.rsplit_once('.').map_or(String::new(), |(_, ext)| ext.to_lowercase());
    match extension.as_str() {
        "pdf" => "application/pdf",
        "zip" => "application/x-zip-compressed",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "txt" => "text/plain",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fijo(valor: f64) -> Azar {
        Box::new(move || valor)
    }

    fn archivo(nombre: &str, datos: &[u8]) -> ArchivoSubido {
        ArchivoSubido { campo: "archivo".into(), nombre: nombre.into(), datos: datos.to_vec() }
    }

    fn campos(lista: &[(&str, &str)]) -> Vec<(String, String)> {
        lista.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
    }

    fn texto(subida: &Subida) -> String {
        String::from_utf8_lossy(&cuerpo(subida)).into_owned()
    }

    /// Los casos de `tests/upload.test.ts`.
    #[test]
    fn sale_como_lo_arma_chrome_los_campos_en_orden_y_el_archivo_al_final() {
        let subida = armar(campos(&[("codPractica", "90001"), ("observaciones", "Va.")]), archivo("caja.pdf", b"%PDF"), &mut fijo(0.0));

        assert_eq!(subida.separador, "----WebKitFormBoundaryAAAAAAAAAAAAAAAA");
        let esperado = [
            "------WebKitFormBoundaryAAAAAAAAAAAAAAAA",
            "Content-Disposition: form-data; name=\"codPractica\"",
            "",
            "90001",
            "------WebKitFormBoundaryAAAAAAAAAAAAAAAA",
            "Content-Disposition: form-data; name=\"observaciones\"",
            "",
            "Va.",
            "------WebKitFormBoundaryAAAAAAAAAAAAAAAA",
            "Content-Disposition: form-data; name=\"archivo\"; filename=\"caja.pdf\"",
            "Content-Type: application/pdf",
            "",
            "%PDF",
            "------WebKitFormBoundaryAAAAAAAAAAAAAAAA--",
            "",
        ];
        assert_eq!(texto(&subida), esperado.join("\r\n"));
    }

    #[test]
    fn el_archivo_va_tal_cual_byte_por_byte() {
        let datos = [0u8, 255, 13, 10, 128];
        let cuerpo = cuerpo(&armar(vec![], archivo("a.bin", &datos), &mut fijo(0.5)));
        let inicio = cuerpo.iter().position(|b| *b == 0).unwrap();
        assert_eq!(&cuerpo[inicio..inicio + 5], &datos);
    }

    #[test]
    fn el_mensaje_respeta_los_saltos_de_linea_como_crlf_igual_que_un_textarea() {
        let subida = armar(campos(&[("observaciones", "uno\ndos\r\ntres")]), archivo("a.txt", b"x"), &mut fijo(0.0));
        assert!(texto(&subida).contains("\r\n\r\nuno\r\ndos\r\ntres\r\n"));
    }

    #[test]
    fn en_el_nombre_del_archivo_las_comillas_y_los_saltos_van_escapados_como_en_chrome() {
        let subida = armar(vec![], archivo("tp \"final\"\n.pdf", b"x"), &mut fijo(0.0));
        assert!(texto(&subida).contains("filename=\"tp %22final%22%0A.pdf\""));
    }

    #[test]
    fn cada_entrega_lleva_un_separador_distinto_con_letras_y_numeros() {
        let separador = armar(vec![], archivo("a.pdf", b"x"), &mut crate::vuelta::azar()).separador;
        let cola = separador.strip_prefix("----WebKitFormBoundary").unwrap();
        assert_eq!(cola.len(), 16);
        assert!(cola.chars().all(|c| c.is_ascii_alphanumeric()));
        // Con el azar más alto no se sale de la lista.
        assert!(armar(vec![], archivo("a.pdf", b"x"), &mut fijo(0.999_999)).separador.ends_with("9999999999999999"));
    }

    #[test]
    fn el_tipo_del_archivo_sale_de_su_extension() {
        let casos = [
            ("tp.PDF", "application/pdf"),
            ("tp.zip", "application/x-zip-compressed"),
            ("informe.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            ("foto.jpeg", "image/jpeg"),
            ("sin-extension", "application/octet-stream"),
            ("codigo.rs", "application/octet-stream"),
        ];
        for (nombre, tipo) in casos {
            assert_eq!(tipo_mime(nombre), tipo, "{nombre}");
        }
    }
}
