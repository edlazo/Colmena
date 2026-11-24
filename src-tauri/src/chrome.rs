//! Cabeceras que manda Chrome en Windows, como `src/main/chrome-headers.ts`. En Electron el motor de
//! red las completa con `Accept-Encoding` y `Accept-Language`; acá se agregan a mano, al final, donde
//! las pone Chrome. La versión de Chrome es la del perfil de wreq-util con el que salen los pedidos,
//! así el User-Agent y la huella TLS dicen lo mismo.

/// La versión de Chrome que se imita: la del perfil `Chrome149` de wreq-util.
pub const VERSION_DE_CHROME: &str = "149";

const ACCEPT_DE_NAVEGACION: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7";

/// Lo que Chrome ofrece descomprimir.
const ACCEPT_ENCODING: &str = "gzip, deflate, br, zstd";

/// Chrome informa solo la versión mayor.
pub fn user_agent(version: &str) -> String {
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{}.0.0.0 Safari/537.36",
        mayor(version)
    )
}

/// Idiomas como los configura Chrome por defecto: el de la interfaz y su idioma base.
pub fn idiomas(locale: &str) -> String {
    let base = locale.split('-').next().unwrap_or(locale);
    if base == locale { locale.to_string() } else { format!("{locale},{base}") }
}

/// `Accept-Language` con los pesos que agrega Chrome: el primero sin peso y después de a 0.1 menos.
pub fn accept_language(idiomas: &str) -> String {
    idiomas
        .split(',')
        .enumerate()
        .map(|(i, idioma)| match i {
            0 => idioma.to_string(),
            _ => format!("{idioma};q=0.{}", 10usize.saturating_sub(i).max(1)),
        })
        .collect::<Vec<_>>()
        .join(",")
}

const GREASE_CARACTERES: [&str; 11] = [" ", "(", ":", "-", ".", "/", ")", ";", "=", "?", "_"];
const GREASE_VERSIONES: [&str; 3] = ["8", "99", "24"];
const ORDENES: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

/// Valor de `sec-ch-ua`. Chrome agrega una marca inventada y cambia el orden según la versión mayor;
/// esto reproduce esa misma cuenta.
pub fn marcas(version: &str) -> String {
    let mayor = mayor(version);
    let semilla: usize = mayor.parse().unwrap_or(0);
    let grease = format!("Not{}A{}Brand", GREASE_CARACTERES[semilla % 11], GREASE_CARACTERES[(semilla + 1) % 11]);
    let marcas = [
        format!("\"{grease}\";v=\"{}\"", GREASE_VERSIONES[semilla % 3]),
        format!("\"Chromium\";v=\"{mayor}\""),
        format!("\"Google Chrome\";v=\"{mayor}\""),
    ];
    let mut ordenadas = [""; 3];
    for (i, posicion) in ORDENES[semilla % 6].iter().enumerate() {
        ordenadas[*posicion] = &marcas[i];
    }
    ordenadas.join(", ")
}

/// Qué espera un pedido del JavaScript del sitio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ajax {
    Json,
    Cualquiera,
}

/// Qué clase de pedido es, para Chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase<'a> {
    /// Ir a una página: una dirección escrita en la barra o un enlace dentro del sitio.
    Navegacion,
    /// Un pedido del JavaScript de la página (jQuery). `con_formulario` si manda campos.
    Ajax { espera: Ajax, con_formulario: bool },
    /// El envío de un formulario con archivo (una entrega), con su separador.
    #[allow(dead_code)] // La usan las entregas, que todavía no están en Rust.
    Subida { separador: &'a str },
}

pub struct Contexto<'a> {
    pub version: &'a str,
    /// Origen de MIeL, por ejemplo `https://miel.unlam.edu.ar`.
    pub origen: &'a str,
    /// Página abierta en este momento, o `None` si todavía no se abrió ninguna.
    pub pagina: Option<&'a str>,
    /// Los idiomas, como los arma `idiomas`.
    pub idiomas: &'a str,
}

/// Las cabeceras de un pedido, en el mismo orden en que las manda Chrome.
pub fn cabeceras(clase: Clase, ctx: &Contexto) -> Vec<(&'static str, String)> {
    let user_agent = user_agent(ctx.version);
    let marcas = marcas(ctx.version);
    let mut lista: Vec<(&'static str, String)> = Vec::new();

    match clase {
        Clase::Ajax { espera, con_formulario } => {
            lista.push(("sec-ch-ua-platform", "\"Windows\"".into()));
            lista.push(("X-Requested-With", "XMLHttpRequest".into()));
            lista.push(("User-Agent", user_agent));
            lista.push((
                "Accept",
                match espera {
                    Ajax::Json => "application/json, text/javascript, */*; q=0.01".into(),
                    Ajax::Cualquiera => "*/*".into(),
                },
            ));
            lista.push(("sec-ch-ua", marcas));
            if con_formulario {
                lista.push(("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8".into()));
            }
            lista.push(("sec-ch-ua-mobile", "?0".into()));
            if con_formulario {
                lista.push(("Origin", ctx.origen.into()));
            }
            lista.push(("Sec-Fetch-Site", "same-origin".into()));
            lista.push(("Sec-Fetch-Mode", "cors".into()));
            lista.push(("Sec-Fetch-Dest", "empty".into()));
            lista.push(("Referer", ctx.pagina.map_or_else(|| format!("{}/", ctx.origen), str::to_string)));
        }
        Clase::Navegacion | Clase::Subida { .. } => {
            let separador = match clase {
                Clase::Subida { separador } => Some(separador),
                _ => None,
            };
            // El envío de un formulario con archivo es una navegación que sale de la página abierta.
            if separador.is_some() {
                lista.push(("Cache-Control", "max-age=0".into()));
            }
            lista.push(("sec-ch-ua", marcas));
            lista.push(("sec-ch-ua-mobile", "?0".into()));
            lista.push(("sec-ch-ua-platform", "\"Windows\"".into()));
            if let Some(separador) = separador {
                lista.push(("Origin", ctx.origen.into()));
                lista.push(("Content-Type", format!("multipart/form-data; boundary={separador}")));
            }
            lista.push(("Upgrade-Insecure-Requests", "1".into()));
            lista.push(("User-Agent", user_agent));
            lista.push(("Accept", ACCEPT_DE_NAVEGACION.into()));
            // Sin página abierta es una dirección escrita en la barra; con una abierta, un enlace dentro del sitio.
            lista.push(("Sec-Fetch-Site", if ctx.pagina.is_some() { "same-origin" } else { "none" }.into()));
            lista.push(("Sec-Fetch-Mode", "navigate".into()));
            lista.push(("Sec-Fetch-User", "?1".into()));
            lista.push(("Sec-Fetch-Dest", "document".into()));
            if let Some(pagina) = ctx.pagina {
                lista.push(("Referer", pagina.into()));
            }
        }
    }

    lista.push(("Accept-Encoding", ACCEPT_ENCODING.into()));
    lista.push(("Accept-Language", accept_language(ctx.idiomas)));
    // La prioridad que Chrome les da: una página es lo más urgente; un pedido del JavaScript, un poco
    // menos. En Electron la agrega sola la red de Chromium; va última, después de la cookie.
    let prioridad = if matches!(clase, Clase::Ajax { .. }) { "u=1, i" } else { "u=0, i" };
    lista.push(("priority", prioridad.into()));
    lista
}

fn mayor(version: &str) -> &str {
    version.split('.').next().unwrap_or(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGEN: &str = "https://miel.unlam.edu.ar";

    fn ctx(pagina: Option<&str>) -> Contexto<'_> {
        Contexto { version: "152.0.7977.149", origen: ORIGEN, pagina, idiomas: "es-419,es" }
    }

    fn nombres(lista: &[(&'static str, String)]) -> Vec<&'static str> {
        lista.iter().map(|(nombre, _)| *nombre).collect()
    }

    fn valor<'a>(lista: &'a [(&'static str, String)], nombre: &str) -> Option<&'a str> {
        lista.iter().find(|(n, _)| *n == nombre).map(|(_, v)| v.as_str())
    }

    #[test]
    fn arma_el_user_agent_de_chrome() {
        assert_eq!(
            user_agent("152.0.7977.149"),
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/152.0.0.0 Safari/537.36"
        );
    }

    /// Valores que mandaron esas versiones reales de Chrome.
    #[test]
    fn reproduce_el_sec_ch_ua_de_chrome() {
        assert_eq!(marcas("120.0.6099.71"), r#""Not_A Brand";v="8", "Chromium";v="120", "Google Chrome";v="120""#);
        assert_eq!(marcas("122.0.6261.95"), r#""Chromium";v="122", "Not(A:Brand";v="24", "Google Chrome";v="122""#);
        assert_eq!(marcas("124.0.6367.61"), r#""Chromium";v="124", "Google Chrome";v="124", "Not-A.Brand";v="99""#);
    }

    #[test]
    fn arma_los_idiomas_como_chrome() {
        assert_eq!(idiomas("es-419"), "es-419,es");
        assert_eq!(idiomas("es"), "es");
        assert_eq!(accept_language("es-419,es"), "es-419,es;q=0.9");
        assert_eq!(accept_language("es"), "es");
    }

    #[test]
    fn la_primera_pagina_sale_como_una_direccion_escrita_en_la_barra() {
        let lista = cabeceras(Clase::Navegacion, &ctx(None));
        assert_eq!(valor(&lista, "Sec-Fetch-Site"), Some("none"));
        assert_eq!(valor(&lista, "Sec-Fetch-Mode"), Some("navigate"));
        assert_eq!(valor(&lista, "Sec-Fetch-User"), Some("?1"));
        assert_eq!(valor(&lista, "Sec-Fetch-Dest"), Some("document"));
        assert_eq!(valor(&lista, "Upgrade-Insecure-Requests"), Some("1"));
        assert!(valor(&lista, "Accept").unwrap().starts_with("text/html,"));
        assert_eq!(valor(&lista, "Referer"), None);
        assert_eq!(valor(&lista, "X-Requested-With"), None);
        assert_eq!(valor(&lista, "priority"), Some("u=0, i"));
    }

    #[test]
    fn las_cabeceras_de_una_navegacion_van_en_el_orden_de_chrome() {
        let pagina = format!("{ORIGEN}/");
        assert_eq!(
            nombres(&cabeceras(Clase::Navegacion, &ctx(Some(&pagina)))),
            [
                "sec-ch-ua",
                "sec-ch-ua-mobile",
                "sec-ch-ua-platform",
                "Upgrade-Insecure-Requests",
                "User-Agent",
                "Accept",
                "Sec-Fetch-Site",
                "Sec-Fetch-Mode",
                "Sec-Fetch-User",
                "Sec-Fetch-Dest",
                "Referer",
                "Accept-Encoding",
                "Accept-Language",
                "priority",
            ]
        );
    }

    #[test]
    fn las_siguientes_salen_como_un_enlace_dentro_del_sitio() {
        let pagina = format!("{ORIGEN}/");
        let lista = cabeceras(Clase::Navegacion, &ctx(Some(&pagina)));
        assert_eq!(valor(&lista, "Sec-Fetch-Site"), Some("same-origin"));
        assert_eq!(valor(&lista, "Referer"), Some(pagina.as_str()));
    }

    #[test]
    fn una_entrega_sale_como_el_envio_de_un_formulario_desde_la_practica() {
        let practica = format!("{ORIGEN}/portafolio/entregas/comision/1001/id/90001");
        let separador = "----WebKitFormBoundaryAAAAAAAAAAAAAAAA";
        let lista = cabeceras(Clase::Subida { separador }, &ctx(Some(&practica)));
        assert_eq!(
            nombres(&lista),
            [
                "Cache-Control",
                "sec-ch-ua",
                "sec-ch-ua-mobile",
                "sec-ch-ua-platform",
                "Origin",
                "Content-Type",
                "Upgrade-Insecure-Requests",
                "User-Agent",
                "Accept",
                "Sec-Fetch-Site",
                "Sec-Fetch-Mode",
                "Sec-Fetch-User",
                "Sec-Fetch-Dest",
                "Referer",
                "Accept-Encoding",
                "Accept-Language",
                "priority",
            ]
        );
        assert_eq!(valor(&lista, "Cache-Control"), Some("max-age=0"));
        assert_eq!(valor(&lista, "Origin"), Some(ORIGEN));
        assert_eq!(valor(&lista, "Content-Type"), Some("multipart/form-data; boundary=----WebKitFormBoundaryAAAAAAAAAAAAAAAA"));
        assert_eq!(valor(&lista, "Referer"), Some(practica.as_str()));
    }

    #[test]
    fn el_login_sale_igual_que_con_jquery() {
        let pagina = format!("{ORIGEN}/");
        let lista = cabeceras(Clase::Ajax { espera: Ajax::Json, con_formulario: true }, &ctx(Some(&pagina)));
        assert_eq!(valor(&lista, "Accept"), Some("application/json, text/javascript, */*; q=0.01"));
        assert_eq!(valor(&lista, "Content-Type"), Some("application/x-www-form-urlencoded; charset=UTF-8"));
        assert_eq!(valor(&lista, "X-Requested-With"), Some("XMLHttpRequest"));
        assert_eq!(valor(&lista, "Origin"), Some(ORIGEN));
        assert_eq!(valor(&lista, "Referer"), Some(pagina.as_str()));
        assert_eq!(valor(&lista, "Sec-Fetch-Mode"), Some("cors"));
        assert_eq!(valor(&lista, "Sec-Fetch-Dest"), Some("empty"));
        assert_eq!(valor(&lista, "Upgrade-Insecure-Requests"), None);
        assert_eq!(valor(&lista, "Sec-Fetch-User"), None);
        assert_eq!(valor(&lista, "priority"), Some("u=1, i"));
    }

    #[test]
    fn una_consulta_get_no_lleva_origin_ni_content_type() {
        let pagina = format!("{ORIGEN}/");
        let lista = cabeceras(Clase::Ajax { espera: Ajax::Cualquiera, con_formulario: false }, &ctx(Some(&pagina)));
        assert_eq!(valor(&lista, "Accept"), Some("*/*"));
        assert_eq!(valor(&lista, "Origin"), None);
        assert_eq!(valor(&lista, "Content-Type"), None);
    }

    #[test]
    fn un_ajax_sin_pagina_abierta_va_con_el_inicio_como_referer() {
        let lista = cabeceras(Clase::Ajax { espera: Ajax::Cualquiera, con_formulario: false }, &ctx(None));
        assert_eq!(valor(&lista, "Referer"), Some("https://miel.unlam.edu.ar/"));
    }
}
