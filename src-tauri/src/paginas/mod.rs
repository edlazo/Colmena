//! Lectura de las páginas de MIeL, como `src/core/miel/pages.ts`. Cada función recibe el HTML de una
//! página y devuelve sus datos, con los mismos nombres de campo. Si la página no es la esperada, es un
//! error: es preferible avisar que guardar datos equivocados.
//!
//! Las fechas van como `aaaa-mm-dd`, o `aaaa-mm-ddThh:mm:ss` cuando MIeL informa la hora.

mod html;

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html};
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use html::{atributo, compactar, leer, primero, texto, texto_de, todos};

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorDePagina {
    /// La página pide iniciar sesión: la sesión venció.
    SinSesion,
    /// La página no tiene la forma esperada: MIeL cambió o respondió otra cosa.
    Inesperada(String),
}

impl fmt::Display for ErrorDePagina {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ErrorDePagina::SinSesion => write!(f, "La sesión de MIeL venció"),
            ErrorDePagina::Inesperada(detalle) => write!(f, "No se pudo leer la página de MIeL: {detalle}"),
        }
    }
}

type Resultado<T> = Result<T, ErrorDePagina>;

fn inesperada<T>(detalle: impl Into<String>) -> Resultado<T> {
    Err(ErrorDePagina::Inesperada(detalle.into()))
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SinLeer {
    pub mensajes: i64,
    pub foro: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comision {
    pub id: String,
    pub nombre: String,
    /// Código de la materia, por ejemplo `3621`.
    pub codigo: String,
    /// Código de la comisión, por ejemplo `01-1300`.
    pub comision: String,
    pub rol: String,
    /// Contadores de no leídos que muestra la página principal.
    pub sin_leer: SinLeer,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MensajeResumen {
    pub id: String,
    pub fecha: String,
    pub remitente: String,
    pub asunto: String,
    pub leido: bool,
    pub adjunto: bool,
    /// Mensaje generado por una entrega o una corrección de una práctica.
    pub de_practica: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct BandejaDeEntrada {
    pub mensajes: Vec<MensajeResumen>,
    /// Cantidad de páginas de la bandeja; `mensajes` trae solo la primera.
    pub paginas: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemaForo {
    pub id: String,
    pub titulo: String,
    pub descripcion: String,
    pub publico: bool,
    pub abierto: bool,
    pub mensajes: i64,
    pub ultimo_mensaje: Option<String>,
    pub sin_leer: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evento {
    pub fecha: String,
    /// Comisión a la que pertenece, o `None` si no corresponde a ninguna de las propias.
    pub comision_id: Option<String>,
    /// Texto de la columna "Curso/Comisión" tal como lo muestra MIeL.
    pub curso: String,
    pub nombre: String,
    pub lugar: String,
    pub horario: String,
}

macro_rules! patron {
    ($nombre:ident, $expresion:expr) => {
        static $nombre: LazyLock<Regex> = LazyLock::new(|| Regex::new($expresion).unwrap());
    };
}

patron!(FECHA_DE_MIEL, r"^(\d{2})/(\d{2})/(\d{4})(?: (\d{2}):(\d{2})(?::(\d{2}))?)?$");
patron!(PAGINAS, r"P[aá]gina \d+ de (\d+)");
patron!(FECHA_CON_HORA, r"(\d{2}/\d{2}/\d{4} \d{2}:\d{2}:\d{2})");
patron!(CANTIDAD_DE_MENSAJES, r"(\d+) mensajes?");

/// El nombre de arriba a la derecha de la página principal, antes de "Mi perfil".
pub fn nombre_de_usuario(html: &str) -> Option<String> {
    let pagina = leer(html);
    let bloque = primero(".nombreUsuario", pagina.root_element())?;
    // El primer texto es el nombre; después vienen los enlaces y sus separadores "·".
    bloque
        .children()
        .filter_map(|hijo| hijo.value().as_text().map(|t| compactar(t)))
        .find(|texto| !texto.is_empty())
}

pub fn pagina_principal(html: &str) -> Resultado<Vec<Comision>> {
    let pagina = abrir(html, "Materias activas")?;
    todos(".materia-bloque", pagina.root_element())
        .into_iter()
        .map(|bloque| {
            let id = exigir_numero(atributo(Some(bloque), "data-id"), "una materia sin número de comisión")?;
            // "3621 - Com: 01-1300 - Alumno/a"
            let detalle_texto = texto(primero(".materia-descripcion > .w3-small", bloque));
            let detalle: Vec<&str> = detalle_texto.split(" - ").collect();
            let Some(comision) = detalle.iter().find(|parte| parte.starts_with("Com:")) else {
                return inesperada(format!("la materia {id} no tiene código y comisión"));
            };
            if detalle.len() < 3 {
                return inesperada(format!("la materia {id} no tiene código y comisión"));
            }
            let insignia = |seccion: &str| {
                numero_o_cero(&texto(primero(&format!(r#"a[href*="/{seccion}/comision/"] .w3-badge"#), bloque)))
            };
            Ok(Comision {
                nombre: texto(primero(".materia-titulo", bloque)),
                codigo: detalle[0].to_string(),
                comision: comision["Com:".len()..].trim().to_string(),
                rol: detalle[detalle.len() - 1].to_string(),
                sin_leer: SinLeer { mensajes: insignia("mensajeria/entrada"), foro: insignia("forov2/temas") },
                id,
            })
        })
        .collect()
}

pub fn bandeja_de_entrada(html: &str) -> Resultado<BandejaDeEntrada> {
    let pagina = abrir(html, "Bandeja de Entrada")?;
    let mensajes = filas("table.tabla-mensajes", pagina.root_element())
        .into_iter()
        .map(|(fila, celdas)| {
            let enlace = primero("a.verMensaje", fila);
            let boton = primero(".botonLeido", fila);
            Ok(MensajeResumen {
                id: exigir_numero(numero_en_enlace(enlace, "id").as_deref(), "un mensaje sin número")?,
                fecha: exigir_fecha(&texto(celdas.first().copied()), "un mensaje")?,
                remitente: texto(celdas.get(1).copied()),
                asunto: texto(enlace),
                leido: match boton {
                    Some(_) => atributo(boton, "data-estado") == Some("1"),
                    None => atributo(Some(fila), "class").unwrap_or("").contains("mensaje-leido"),
                },
                adjunto: celdas.get(2).is_some_and(|celda| celda.children().any(|hijo| hijo.value().is_element())),
                de_practica: boton.is_some() && atributo(boton, "data-practica") != Some("0"),
            })
        })
        .collect::<Resultado<Vec<_>>>()?;

    let principal = texto(primero("main", pagina.root_element()));
    let paginas = PAGINAS.captures(&principal).and_then(|c| c[1].parse().ok()).unwrap_or(1);
    Ok(BandejaDeEntrada { mensajes, paginas })
}

pub fn temas_del_foro(html: &str) -> Resultado<Vec<TemaForo>> {
    let pagina = abrir(html, "Temas")?;
    todos(".foro-tema", pagina.root_element())
        .into_iter()
        .map(|tema| {
            let descripcion = primero(".w3-padding-4", tema);
            let etiqueta = descripcion.and_then(|d| primero(".w3-text-indigo", d));
            // "42 mensajes · Último mensaje 13/10/2026 13:17:23"
            let pie = texto(primero(".w3-text-grey", tema));
            Ok(TemaForo {
                id: exigir_numero(numero_en_enlace(primero("a", tema), "tema").as_deref(), "un tema del foro sin número")?,
                titulo: texto(primero("strong", tema)),
                // La etiqueta "Tema público" va dentro del mismo bloque que la descripción.
                descripcion: descripcion.map_or_else(String::new, |d| {
                    texto_de(d.children().filter(|hijo| etiqueta.is_none_or(|e| e.id() != hijo.id())))
                }),
                publico: etiqueta.is_some(),
                abierto: atributo(primero(".foro-icono", tema), "title") == Some("Tema abierto"),
                mensajes: CANTIDAD_DE_MENSAJES.captures(&pie).and_then(|c| c[1].parse().ok()).unwrap_or(0),
                ultimo_mensaje: FECHA_CON_HORA.captures(&pie).and_then(|c| fecha_de_miel(&c[1])),
                sin_leer: numero_o_cero(&texto(primero(".badge-icono", tema))),
            })
        })
        .collect()
}

pub fn calendario(html: &str) -> Resultado<Vec<Evento>> {
    let pagina = abrir(html, "Eventos")?;
    let comisiones: HashMap<String, String> = todos("#filtroComision option", pagina.root_element())
        .into_iter()
        .map(|opcion| (texto(Some(opcion)), atributo(Some(opcion), "value").unwrap_or("").to_string()))
        .collect();

    filas("main table", pagina.root_element())
        .into_iter()
        .map(|(_, celdas)| {
            let celda = |i: usize| texto(celdas.get(i).copied());
            let curso = celda(1);
            // Los valores -1 y 0 del filtro son "todos" y "calendario personal".
            let comision_id = comisiones.get(&curso).filter(|id| id.parse::<f64>().is_ok_and(|n| n > 0.0)).cloned();
            Ok(Evento {
                fecha: exigir_fecha(&celda(0), "un evento")?,
                comision_id,
                curso,
                nombre: celda(2),
                lugar: celda(3),
                horario: celda(4),
            })
        })
        .collect()
}

/// Convierte `dd/mm/aaaa` o `dd/mm/aaaa hh:mm[:ss]` al formato de la app. `None` si no es una fecha.
pub fn fecha_de_miel(valor: &str) -> Option<String> {
    let partes = FECHA_DE_MIEL.captures(valor.trim())?;
    let fecha = format!("{}-{}-{}", &partes[3], &partes[2], &partes[1]);
    Some(match (partes.get(4), partes.get(5)) {
        (Some(hora), Some(minuto)) => {
            let segundo = partes.get(6).map_or("00", |s| s.as_str());
            format!("{fecha}T{}:{}:{segundo}", hora.as_str(), minuto.as_str())
        }
        _ => fecha,
    })
}

/// ¿Es la página de ingreso? Así responde MIeL cuando la sesión venció.
pub fn es_pagina_de_ingreso(html: &str) -> bool {
    tiene_ingreso(&leer(html))
}

fn tiene_ingreso(pagina: &Html) -> bool {
    primero("#formLogin", pagina.root_element()).is_some()
}

/// Abre una página y comprueba que sea la esperada por su título.
fn abrir(html: &str, titulo: &str) -> Resultado<Html> {
    let pagina = leer(html);
    if tiene_ingreso(&pagina) {
        return Err(ErrorDePagina::SinSesion);
    }
    let encontrado = texto(primero("main h1", pagina.root_element()));
    if !sin_acentos(&encontrado).contains(&sin_acentos(titulo)) {
        return inesperada(format!("se esperaba \"{titulo}\" y llegó \"{}\"", recortar(&encontrado, 60)));
    }
    Ok(pagina)
}

/// Filas con datos de las tablas que coinciden con `css`, sin las de encabezado.
fn filas<'a>(css: &str, raiz: ElementRef<'a>) -> Vec<(ElementRef<'a>, Vec<ElementRef<'a>>)> {
    todos(&format!("{css} tr"), raiz)
        .into_iter()
        .map(|fila| (fila, todos("td", fila)))
        .filter(|(_, celdas)| !celdas.is_empty())
        .collect()
}

/// Número que sigue a `/<nombre>/` en la dirección de un enlace.
fn numero_en_enlace(enlace: Option<ElementRef>, nombre: &str) -> Option<String> {
    let direccion = atributo(enlace, "href")?;
    let marca = format!("/{nombre}/");
    let resto = &direccion[direccion.find(&marca)? + marca.len()..];
    let numero: String = resto.chars().take_while(char::is_ascii_digit).collect();
    (!numero.is_empty()).then_some(numero)
}

fn exigir_numero(id: Option<&str>, problema: &str) -> Resultado<String> {
    match id {
        Some(id) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => Ok(id.to_string()),
        _ => inesperada(format!("hay {problema}")),
    }
}

fn exigir_fecha(valor: &str, que: &str) -> Resultado<String> {
    fecha_de_miel(valor).map_or_else(|| inesperada(format!("{que} tiene una fecha ilegible: \"{}\"", recortar(valor, 30))), Ok)
}

/// Como `Number(texto) || 0` de JavaScript para los contadores: un entero, o 0 si no hay.
fn numero_o_cero(valor: &str) -> i64 {
    valor.trim().parse().unwrap_or(0)
}

/// Los primeros `largo` caracteres, contados como `slice` de JavaScript, para los mensajes de error.
fn recortar(valor: &str, largo: usize) -> String {
    String::from_utf16_lossy(&valor.encode_utf16().take(largo).collect::<Vec<_>>())
}

/// Sin acentos ni mayúsculas, para comparar títulos: saca los acentos combinados (U+0300 a U+036F).
fn sin_acentos(valor: &str) -> String {
    valor.nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().to_lowercase()
}

#[cfg(test)]
mod tests;
