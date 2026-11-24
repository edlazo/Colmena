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
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use html::{atributo, compactar, es_espacio, leer, primero, texto, texto_con_renglones, texto_de, todos};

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SinLeer {
    pub mensajes: i64,
    pub foro: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BandejaDeEntrada {
    pub mensajes: Vec<MensajeResumen>,
    /// Cantidad de páginas de la bandeja; `mensajes` trae solo la primera.
    pub paginas: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Practica {
    /// `0` es el renglón "Otras prácticas", que existe en todas las comisiones.
    pub id: String,
    pub nombre: String,
    /// Unidad o grupo bajo el que MIeL muestra la práctica.
    pub unidad: String,
    /// `Obligatoria`, `Opcional` o el texto que muestre MIeL.
    pub tipo: String,
    pub vencimiento: Option<String>,
    pub entrega: Option<String>,
    pub correccion: Option<String>,
    pub estado: Option<String>,
    pub nota: Option<String>,
}

/// Un paso del historial de una práctica: una entrega hecha o una corrección del docente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum PasoHistorial {
    Entrega {
        /// 1 para "1º ENTREGA"; una entrega nueva se suma a las anteriores.
        numero: Option<i64>,
        fecha: String,
        archivo: Option<String>,
        /// Nombre del grupo si fue grupal, por ejemplo `Grupo 03`.
        grupo: Option<String>,
        /// Mensaje para el docente.
        mensaje: Option<String>,
    },
    /// Puede llegar sin entrega, por ejemplo para marcarla vencida.
    Correccion {
        fecha: String,
        /// `VISTO`, `VENCIDO`, `APROBADO` o lo que escriba MIeL.
        estado: Option<String>,
        nota: Option<String>,
        observaciones: Option<String>,
        corrector: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpcionDeEntrega {
    pub id: String,
    pub nombre: String,
}

/// El formulario de entrega de una práctica, como `FormularioDeEntrega` de `src/shared/entregas.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormularioDeEntrega {
    /// Lo que MIeL manda como `codPractica`.
    pub cod_practica: String,
    /// A quién va la entrega, como `APELLIDO, NOMBRE`. El `0` es "Todos los docentes de la comisión".
    pub docentes: Vec<OpcionDeEntrega>,
    /// MIeL marca sola la casilla "Entrega grupal" cuando la práctica lo es.
    pub grupal: bool,
    /// El grupo del alumno y, con `0`, "Otro grupo". Vacío si no se puede entregar en grupo.
    pub grupos: Vec<OpcionDeEntrega>,
}

/// La página de una práctica, leída una vez: su formulario de entrega y cuántas entregas muestra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaginaDeEntrega {
    pub form: Option<FormularioDeEntrega>,
    pub entregas: usize,
}

/// Un mensaje abierto. Abrirlo lo marca como leído en MIeL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MensajeCompleto {
    pub id: String,
    pub asunto: String,
    pub remitente: String,
    /// Rol de quien lo mandó, por ejemplo `Tutor/a` o `Alumno/a`.
    pub rol: String,
    pub fecha: String,
    /// Cuerpo del mensaje, con un renglón por párrafo.
    pub texto: String,
}

/// Una publicación dentro de un tema del foro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicacionForo {
    pub id: String,
    /// Publicación con la que empieza el hilo; es la misma `id` si no es una respuesta.
    pub hilo_id: String,
    pub autor: String,
    /// Rol de quien publicó, sin la comisión: `Tutor/a`, `Alumno/a`.
    pub rol: String,
    pub fecha: String,
    pub texto: String,
}

/// A quién se le escribe, como lo manda MIeL: un campo `<tipo>[]` con el número. `tutores` con `0` es
/// "Todos los tutores".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destinatario {
    pub tipo: String,
    pub id: String,
}

/// Un docente de la lista de destinatarios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Docente {
    pub tipo: String,
    pub id: String,
    pub nombre: String,
}

/// Lo que hace falta para responder un mensaje recibido: a quién y el número del mensaje.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Respuesta {
    pub responde_a: String,
    /// Quien escribió el mensaje: MIeL lo deja fijo como destinatario.
    pub destinatario: Destinatario,
}

/// Una fila de la bandeja de enviados. La fecha va sin hora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MensajeEnviado {
    pub id: String,
    pub fecha: String,
    pub destinatario: String,
    pub asunto: String,
}

/// Un mensaje enviado abierto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MensajeEnviadoCompleto {
    pub id: String,
    pub asunto: String,
    pub para: String,
    pub fecha: String,
    pub texto: String,
}

/// Una carpeta del material de una comisión (MIeL las arma por tema), con sus secciones en orden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarpetaMaterial {
    pub nombre: String,
    pub descripcion: Option<String>,
    pub secciones: Vec<SeccionMaterial>,
}

/// Un grupo dentro de una carpeta: una clase, las guías, la bibliografía.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeccionMaterial {
    pub nombre: String,
    pub descripcion: Option<String>,
    pub elementos: Vec<ElementoMaterial>,
}

/// Los archivos se bajan; de los links y los videos se guarda solo la dirección.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoDeElemento {
    Archivo,
    Link,
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementoMaterial {
    pub id: String,
    pub tipo: TipoDeElemento,
    pub nombre: String,
    pub descripcion: Option<String>,
    /// `Obligatoria`, `Complementaria` o el texto que muestre MIeL.
    pub lectura: String,
    pub subida: String,
    /// Aproximado: MIeL lo redondea a KB. `None` en links y videos.
    pub bytes: Option<i64>,
    /// Ruta de descarga en MIeL si es un archivo; la dirección completa si es un link o un video.
    pub url: String,
    /// Nombre del archivo con su extensión, por ejemplo `guia-1.pdf`. `None` en links y videos.
    pub archivo: Option<String>,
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
patron!(NUMERO, r"(\d+)");
patron!(SOLO_GUIONES, r"^-*$");
patron!(DESTINO_DE_ENTREGA, r"^(https?://[^/]+)?/portafolio/event/nuevaEntrega/comision/\d+$");
// MIeL marca la casilla "Entrega grupal" con un script al cargar la página, no con `checked`.
patron!(MARCA_GRUPAL, r#"\$\(\s*['"]#grupal['"]\s*\)\.click\(\)"#);
patron!(DE, r"^De:\s*");
patron!(ANTES_DEL_ROL, r"^[·\s]+");
patron!(COMISION_DEL_ROL, r"\s*\(com[^)]*\)\s*$");
patron!(ALUMNO, r"(?i)alumn");
patron!(DESTINO_DE_RESPUESTA, r"/mensajeria/event/enviarRespuesta/comision/\d+$");
patron!(DESTINO_DE_MENSAJE, r"/mensajeria/event/enviarMensaje/comision/\d+$");
patron!(TIPO_DE_CONTACTO, r"^[a-zA-Z_]+$");
patron!(PARA, r"^Para:\s*");
patron!(RUTA_DE_DESCARGA, r"/contenido/event/descargarElemento/comision/\d+/a/[^/]+/id/\d+$");
patron!(DESCARGAR, r"^Descargar\s+");
patron!(TAMANO, r"(?i)^([\d.,]+)\s*(B|KB|MB|GB)$");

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

pub fn practicas(html: &str) -> Resultado<Vec<Practica>> {
    let pagina = abrir(html, "Prácticas")?;
    filas("main table", pagina.root_element())
        .into_iter()
        .map(|(_, celdas)| match celdas.get(..8) {
            Some(celdas) => practica_de_fila(celdas.try_into().unwrap()),
            None => inesperada("la tabla de prácticas cambió de columnas"),
        })
        .collect()
}

fn practica_de_fila([practica, tipo, vencimiento, detalle, entrega, correccion, estado, nota]: [ElementRef; 8]) -> Resultado<Practica> {
    // La primera celda trae la unidad, un salto de línea y el enlace con el nombre.
    let unidad = texto_de(practica.children().filter(|hijo| hijo.value().is_text()));
    let nombre = texto(primero("a", practica));
    Ok(Practica {
        id: exigir_numero(numero_en_enlace(primero("a", detalle), "id").as_deref(), "una práctica sin número")?,
        nombre: if nombre.is_empty() { unidad.clone() } else { nombre },
        unidad,
        tipo: texto(Some(tipo)),
        vencimiento: fecha_o_texto(vencimiento),
        entrega: fecha_o_texto(entrega),
        correccion: fecha_o_texto(correccion),
        estado: opcional(estado),
        nota: opcional(nota),
    })
}

/// Historial de una práctica: entregas y correcciones, de la más nueva a la más vieja. De una entrega
/// grupal se guarda solo el nombre del grupo: la lista trae nombres y DNI de otros alumnos.
pub fn practica(html: &str) -> Resultado<Vec<PasoHistorial>> {
    historial(&abrir(html, "Entrega de prácticas")?)
}

fn historial(pagina: &Html) -> Resultado<Vec<PasoHistorial>> {
    todos("main .entrega, main .correccion", pagina.root_element())
        .into_iter()
        .map(|bloque| {
            // Cada dato es un renglón con la etiqueta a la izquierda (m3) y el valor a la derecha (m9).
            let campo = |etiqueta: &str| {
                let etiqueta = sin_acentos(etiqueta);
                todos(".w3-row", bloque)
                    .into_iter()
                    .find(|renglon| sin_acentos(&texto(primero(".m3", *renglon))).starts_with(&etiqueta))
                    .and_then(|renglon| primero(".m9", renglon))
            };
            let valor = |etiqueta: &str| campo(etiqueta).and_then(opcional);
            let fecha = exigir_fecha(&texto(campo("Fecha y hora")), "un paso del historial de la práctica")?;

            if bloque.value().classes().any(|clase| clase == "correccion") {
                let observaciones = texto_con_renglones(campo("Observaciones"));
                return Ok(PasoHistorial::Correccion {
                    fecha,
                    estado: valor("Estado"),
                    nota: valor("Calificación"),
                    observaciones: (!SOLO_GUIONES.is_match(&observaciones)).then_some(observaciones),
                    corrector: valor("Corregido por"),
                });
            }
            let grupal = campo("Entrega grupal");
            let archivo = campo("Práctica enviada").map(|enviada| texto(primero("a", enviada)));
            let grupo = grupal
                .filter(|grupal| sin_acentos(&texto(Some(*grupal))).starts_with("si"))
                .map(|grupal| texto(primero("strong", grupal)));
            Ok(PasoHistorial::Entrega {
                numero: NUMERO
                    .captures(&texto(primero("strong", bloque)))
                    .and_then(|c| c[1].parse().ok())
                    .filter(|numero| *numero != 0),
                fecha,
                archivo: archivo.filter(|archivo| !archivo.is_empty()),
                grupo: grupo.filter(|grupo| !grupo.is_empty()),
                mensaje: valor("Mensaje"),
            })
        })
        .collect()
}

/// El formulario "Nueva entrega" del detalle de una práctica, o `None` si MIeL no lo muestra. Solo se
/// lee lo que hace falta para entregar: los docentes, si es grupal y los grupos.
pub fn formulario_de_entrega(html: &str) -> Resultado<Option<FormularioDeEntrega>> {
    formulario(&abrir(html, "Entrega de prácticas")?, html)
}

fn formulario(pagina: &Html, html: &str) -> Resultado<Option<FormularioDeEntrega>> {
    let Some(form) = primero("#formNuevaEntrega", pagina.root_element()) else { return Ok(None) };
    // La primera opción de cada desplegable es "-- Seleccione… --", sin valor.
    let opciones = |css: &str| -> Vec<OpcionDeEntrega> {
        todos(&format!("{css} option"), form)
            .into_iter()
            .map(|opcion| OpcionDeEntrega {
                id: atributo(Some(opcion), "value").unwrap_or("").to_string(),
                nombre: texto(Some(opcion)),
            })
            .filter(|opcion| !opcion.id.is_empty() && opcion.id.bytes().all(|b| b.is_ascii_digit()))
            .collect()
    };

    // La app manda la entrega a esta dirección: si MIeL la cambia, mejor no entregar a ciegas.
    if !DESTINO_DE_ENTREGA.is_match(atributo(Some(form), "action").unwrap_or("")) {
        return inesperada("el formulario de entrega se manda a otra dirección");
    }
    let cod_practica = atributo(primero("#codPractica", form), "value").unwrap_or("");
    if cod_practica.is_empty() || !cod_practica.bytes().all(|b| b.is_ascii_digit()) {
        return inesperada("el formulario de entrega no trae el número de la práctica");
    }
    let docentes = opciones("#tutorDestinatario");
    let casilla = primero("#grupal", form);
    if docentes.is_empty() {
        return inesperada("el formulario de entrega no trae docentes");
    }
    Ok(Some(FormularioDeEntrega {
        cod_practica: cod_practica.to_string(),
        docentes,
        grupal: casilla.is_some() && MARCA_GRUPAL.is_match(html),
        grupos: if casilla.is_some() { opciones("#grupo") } else { vec![] },
    }))
}

/// La página de una práctica, leída una vez: su formulario de entrega y cuántas entregas muestra su historial.
pub fn pagina_de_entrega(html: &str) -> Resultado<PaginaDeEntrega> {
    let pagina = abrir(html, "Entrega de prácticas")?;
    let form = formulario(&pagina, html)?;
    let entregas = historial(&pagina)?.iter().filter(|paso| matches!(paso, PasoHistorial::Entrega { .. })).count();
    Ok(PaginaDeEntrega { form, entregas })
}

/// Lo que comparten un mensaje recibido y uno enviado, abiertos: la cabecera, el asunto, la fecha con
/// hora y el texto.
struct MensajeAbierto<'a> {
    raiz: ElementRef<'a>,
    cabecera: ElementRef<'a>,
    asunto: String,
    fecha: String,
    texto: String,
}

fn mensaje_abierto<'a>(pagina: &'a Html, que: &str) -> Resultado<MensajeAbierto<'a>> {
    if tiene_ingreso(pagina) {
        return Err(ErrorDePagina::SinSesion);
    }
    let raiz = pagina.root_element();
    let Some(cabecera) = primero("main .w3-row.w3-section .w3-rest", raiz) else {
        return inesperada(format!("{que} no tiene la forma esperada"));
    };
    let texto_de_la_cabecera = texto(Some(cabecera));
    let fecha_con_hora = FECHA_CON_HORA.captures(&texto_de_la_cabecera).map_or("", |c| c.get(1).unwrap().as_str());
    Ok(MensajeAbierto {
        raiz,
        cabecera,
        asunto: texto(primero("main h1", raiz)),
        fecha: exigir_fecha(fecha_con_hora, que)?,
        texto: texto_con_renglones(primero(".contrastify", cabecera)),
    })
}

pub fn mensaje(html: &str) -> Resultado<MensajeCompleto> {
    let pagina = leer(html);
    let MensajeAbierto { raiz, cabecera, asunto, fecha, texto: cuerpo } = mensaje_abierto(&pagina, "el mensaje")?;
    let Some(id) = atributo(primero("#respondeA", raiz), "value").filter(|id| !id.is_empty()) else {
        return inesperada("el mensaje no tiene la forma esperada");
    };

    // "De: Apellido, Nombre" y al lado "· Tutor/a".
    Ok(MensajeCompleto {
        asunto,
        remitente: DE.replace(&texto(primero(".w3-medium", cabecera)), "").into_owned(),
        rol: ANTES_DEL_ROL.replace(&texto(primero("span.w3-text-grey", cabecera)), "").into_owned(),
        fecha,
        texto: cuerpo,
        id: exigir_numero(Some(id), "un mensaje sin número")?,
    })
}

/// El formulario para responder un mensaje recibido, o `None` si MIeL no ofrece a quién responderle.
/// El destinatario lo deja fijo un script de la página (`var remitente = {…}`).
pub fn formulario_de_respuesta(html: &str) -> Resultado<Option<Respuesta>> {
    let pagina = leer(html);
    if tiene_ingreso(&pagina) {
        return Err(ErrorDePagina::SinSesion);
    }
    let Some(form) = primero("#formResponder", pagina.root_element()) else { return Ok(None) };
    revisar_formulario(form, &DESTINO_DE_RESPUESTA, &["#respondeA", "#textoBase64[name=texto]"])?;
    let responde_a =
        exigir_numero(atributo(primero("#respondeA", form), "value"), "una respuesta sin el número del mensaje")?;

    // Como el script de MIeL: sin remitente, responde a `destinatario[0]`. Esa rama todavía no se vio en
    // una página real; si su forma es otra, el mensaje queda como "no se puede responder".
    let contacto = match valor_de_script(html, "remitente")? {
        Some(remitente) if !remitente.is_null() => remitente,
        _ => match valor_de_script(html, "destinatario")?.and_then(|lista| lista.get(0).cloned()) {
            Some(primero) if !primero.is_null() => primero,
            _ => return Ok(None),
        },
    };
    // `String(…)` de JavaScript: un número queda como sus cifras, y sin valor queda vacío.
    let como_texto = |campo: &str| match contacto.get(campo) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(texto)) => texto.clone(),
        Some(otro) => otro.to_string(),
    };
    let id = como_texto("contactId");
    let tipo = como_texto("contactType");
    // El tipo va como nombre de campo (`<tipo>[]`): solo letras y guion bajo.
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || !TIPO_DE_CONTACTO.is_match(&tipo) {
        return inesperada("el remitente del mensaje no tiene la forma esperada");
    }
    Ok(Some(Respuesta { responde_a, destinatario: Destinatario { tipo, id } }))
}

/// El valor de `var <nombre> = …;` en un script de la página, o `None` si no está. Va hasta el final del renglón.
fn valor_de_script(html: &str, nombre: &str) -> Resultado<Option<Value>> {
    let patron = Regex::new(&format!(r"(?mR)var {nombre} = (.*);\s*$")).unwrap();
    let Some(partes) = patron.captures(html) else { return Ok(None) };
    serde_json::from_str(&partes[1])
        .map(Some)
        .or_else(|_| inesperada(format!("el {nombre} del mensaje no se puede leer")))
}

/// Los docentes a los que se les puede escribir desde Redactar. De los alumnos de la lista no se lee nada.
pub fn formulario_de_redactar(html: &str) -> Resultado<Vec<Docente>> {
    let pagina = abrir(html, "Nuevo mensaje")?;
    let Some(form) = primero("#formRedactar", pagina.root_element()) else {
        return inesperada("la página para redactar no trae el formulario");
    };
    revisar_formulario(form, &DESTINO_DE_MENSAJE, &["#borrador", "#asunto", "#textoBase64[name=texto]"])?;

    let enlaces = todos(r#"#listaDestinatarios a[data-type="tutor"], #listaDestinatarios a[data-type="tutores"]"#, form);
    let docentes = enlaces
        .into_iter()
        .map(|enlace| {
            // El `title` trae el nombre limpio; si falta, el texto propio del enlace (el ícono de adentro dice "school").
            let titulo = atributo(Some(enlace), "title").unwrap_or("").trim_matches(es_espacio);
            let nombre = if titulo.is_empty() {
                texto_de(enlace.children().filter(|hijo| hijo.value().is_text()))
            } else {
                titulo.to_string()
            };
            if nombre.is_empty() {
                return inesperada("hay un docente sin nombre");
            }
            Ok(Docente {
                tipo: atributo(Some(enlace), "data-type").unwrap_or("").to_string(),
                id: exigir_numero(atributo(Some(enlace), "data-id"), "un docente sin número")?,
                nombre,
            })
        })
        .collect::<Resultado<Vec<_>>>()?;
    if docentes.is_empty() {
        return inesperada("la página para redactar no trae docentes");
    }
    Ok(docentes)
}

/// La primera página de la bandeja de enviados, del más nuevo al más viejo.
pub fn enviados(html: &str) -> Resultado<Vec<MensajeEnviado>> {
    let pagina = abrir(html, "Bandeja de Salida")?;
    filas("table.tabla-mensajes", pagina.root_element())
        .into_iter()
        .map(|(fila, celdas)| {
            let enlace = primero("a.verMensaje", fila);
            Ok(MensajeEnviado {
                id: exigir_numero(numero_en_enlace(enlace, "id").as_deref(), "un mensaje enviado sin número")?,
                fecha: exigir_fecha(&texto(celdas.first().copied()), "un mensaje enviado")?,
                destinatario: texto(celdas.get(1).copied()),
                asunto: texto(enlace),
            })
        })
        .collect()
}

/// Un mensaje enviado abierto: lo que hace falta para reconocer uno recién mandado.
pub fn enviado(html: &str) -> Resultado<MensajeEnviadoCompleto> {
    let pagina = leer(html);
    let MensajeAbierto { cabecera, asunto, fecha, texto: cuerpo, .. } = mensaje_abierto(&pagina, "el mensaje enviado")?;
    // El número solo figura en el enlace para reenviarlo. El texto del mensaje está en la misma cabecera:
    // un enlace a otro enviado dentro del texto no cuenta.
    let cuerpo_del_mensaje = primero(".contrastify", cabecera).map(|c| c.id());
    let reenviar = todos(r#"a[href*="/enviado/"]"#, cabecera)
        .into_iter()
        .find(|enlace| !enlace.ancestors().any(|ancestro| Some(ancestro.id()) == cuerpo_del_mensaje));
    let para = todos(".w3-text-grey", cabecera)
        .into_iter()
        .map(|renglon| texto(Some(renglon)))
        .find(|renglon| renglon.starts_with("Para:"))
        .map(|renglon| PARA.replace(&renglon, "").into_owned());
    // Sin destinatario, la comprobación del envío no tendría con qué comparar.
    let Some(para) = para.filter(|para| !para.is_empty()) else {
        return inesperada("el mensaje enviado no dice a quién fue");
    };
    Ok(MensajeEnviadoCompleto {
        id: exigir_numero(numero_en_enlace(reenviar, "enviado").as_deref(), "un mensaje enviado sin número")?,
        asunto,
        para,
        fecha,
        texto: cuerpo,
    })
}

/// La app manda los mensajes a esta dirección con estos campos: si MIeL los cambia, mejor no mandar a ciegas.
fn revisar_formulario(form: ElementRef, destino: &Regex, campos: &[&str]) -> Resultado<()> {
    if !destino.is_match(atributo(Some(form), "action").unwrap_or("")) {
        return inesperada("el formulario de mensajes se manda a otra dirección");
    }
    match campos.iter().find(|campo| primero(campo, form).is_none()) {
        Some(falta) => inesperada(format!("al formulario de mensajes le falta {falta}")),
        None => Ok(()),
    }
}

/// El material de una comisión: todas sus carpetas, secciones y archivos vienen en una sola página.
pub fn material(html: &str) -> Resultado<Vec<CarpetaMaterial>> {
    let pagina = abrir(html, "Archivos")?;
    let mut carpetas: Vec<CarpetaMaterial> = vec![];
    // Cada carpeta es un botón para desplegarla seguido de su contenido.
    for bloque in todos(".w3-accordion > div", pagina.root_element()) {
        let tiene = |clase: &str| bloque.value().classes().any(|c| c == clase);
        if tiene("desplegarModulo") {
            let (nombre, descripcion) = nombre_y_descripcion(bloque);
            carpetas.push(CarpetaMaterial { nombre, descripcion, secciones: vec![] });
        } else if tiene("w3-accordion-content") {
            let Some(carpeta) = carpetas.last_mut() else { return inesperada("hay material fuera de una carpeta") };
            carpeta.secciones.extend(secciones_del_material(bloque)?);
        }
    }
    Ok(carpetas)
}

/// Cada sección es un renglón de encabezado seguido de los renglones de sus archivos.
fn secciones_del_material(contenido: ElementRef) -> Resultado<Vec<SeccionMaterial>> {
    let mut secciones: Vec<SeccionMaterial> = vec![];
    for fila in todos("tr", contenido) {
        if let Some(encabezado) = primero("th", fila) {
            let (nombre, descripcion) = nombre_y_descripcion(encabezado);
            secciones.push(SeccionMaterial { nombre, descripcion, elementos: vec![] });
            continue;
        }
        let Some(seccion) = secciones.last_mut() else {
            return inesperada("hay un archivo del material fuera de una sección");
        };
        seccion.elementos.push(elemento_del_material(fila)?);
    }
    Ok(secciones)
}

fn elemento_del_material(fila: ElementRef) -> Resultado<ElementoMaterial> {
    let celdas = todos("td", fila);
    let [_, nombre, lectura, subida, tamano, descarga] = match celdas.get(..6) {
        Some(celdas) => <[ElementRef; 6]>::try_from(celdas).unwrap(),
        None => return inesperada("la tabla del material cambió de columnas"),
    };
    let enlace = primero("a", descarga);
    let direccion = atributo(enlace, "href").unwrap_or("");
    let (nombre, descripcion) = nombre_y_descripcion(nombre);
    let lectura = texto(Some(lectura));
    let subida = exigir_fecha(&texto(Some(subida)), "un archivo del material")?;

    // Los links y los videos llevan este botón: al abrirlos, la página avisa a MIeL con su número.
    let tiene = |clase: &str| enlace.is_some_and(|e| e.value().classes().any(|c| c == clase));
    if tiene("btnMarcarDescargado") {
        return Ok(ElementoMaterial {
            id: exigir_numero(atributo(enlace, "data-id-archivo"), "un link del material sin número")?,
            tipo: if tiene("popup-video") { TipoDeElemento::Video } else { TipoDeElemento::Link },
            nombre,
            descripcion,
            lectura,
            subida,
            bytes: None,
            url: direccion.to_string(),
            archivo: None,
        });
    }
    let Some(ruta) = RUTA_DE_DESCARGA.find(direccion) else {
        return inesperada("un archivo del material no tiene enlace de descarga");
    };
    let archivo = DESCARGAR.replace(atributo(enlace, "title").unwrap_or(""), "").into_owned();
    Ok(ElementoMaterial {
        id: exigir_numero(numero_en_enlace(enlace, "id").as_deref(), "un archivo del material sin número")?,
        tipo: TipoDeElemento::Archivo,
        nombre,
        descripcion,
        lectura,
        subida,
        bytes: tamano_en_bytes(&texto(Some(tamano))),
        url: ruta.as_str().to_string(),
        archivo: (!archivo.is_empty()).then_some(archivo),
    })
}

/// El nombre es el texto del bloque; la descripción, si hay, va en un `div` oculto adentro.
fn nombre_y_descripcion(bloque: ElementRef) -> (String, Option<String>) {
    let descripcion = primero("div", bloque);
    let nombre = texto_de(bloque.children().filter(|hijo| descripcion.is_none_or(|d| d.id() != hijo.id())));
    let descripcion = texto(descripcion);
    (nombre, (!descripcion.is_empty()).then_some(descripcion))
}

/// `1.289 KB` en bytes, o `None` si no hay tamaño.
fn tamano_en_bytes(valor: &str) -> Option<i64> {
    let partes = TAMANO.captures(valor)?;
    let unidad = ["B", "KB", "MB", "GB"].iter().position(|u| u.eq_ignore_ascii_case(&partes[2]))?;
    // Como `Number()` de JavaScript: los puntos son de miles y la primera coma, la de los decimales.
    let numero = partes[1].replace('.', "").replacen(',', ".", 1);
    let numero: f64 = if numero.is_empty() { 0.0 } else { numero.parse().ok()? };
    Some((numero * 1024f64.powi(unidad as i32)).round() as i64)
}

pub fn publicaciones(html: &str) -> Resultado<Vec<PublicacionForo>> {
    // El título es "Tema: <nombre>"; la lista de temas dice "Temas abiertos" y no tiene que pasar.
    let pagina = abrir(html, "Tema:")?;
    todos("li.foro-mensaje", pagina.root_element())
        .into_iter()
        .map(|publicacion| {
            let id = atributo(Some(publicacion), "id").unwrap_or("").replacen("idMensaje-", "", 1);
            let id = exigir_numero(Some(&id), "una publicación sin número")?;
            // Primero el nombre, después "Tutor/a (com 02-1600)" y "Enviado el 25/09/2026 10:45:02".
            let datos: Vec<String> = todos(".w3-text-gray", publicacion).into_iter().map(|d| texto(Some(d))).collect();
            let rol = datos.iter().find(|d| !d.starts_with("Enviado")).map_or("", String::as_str);
            let enviado = datos.iter().find(|d| d.starts_with("Enviado")).map_or("", String::as_str);
            let fecha_con_hora = FECHA_CON_HORA.captures(enviado).map_or("", |c| c.get(1).unwrap().as_str());
            Ok(PublicacionForo {
                hilo_id: atributo(Some(publicacion), "data-idmensajepadre").map_or_else(|| id.clone(), str::to_string),
                autor: texto(primero("strong", publicacion)),
                rol: COMISION_DEL_ROL.replace(rol, "").into_owned(),
                fecha: exigir_fecha(fecha_con_hora, "una publicación del foro")?,
                texto: texto_con_renglones(primero(".foro-contenido-mensaje", publicacion)),
                id,
            })
        })
        .collect()
}

/// Publicaciones de docentes: el foro queda sin las de alumnos, que no se guardan. Sin rol (MIeL
/// cambió la página) no cuenta como docente: ante la duda, no se guarda.
pub fn es_docente(rol: &str) -> bool {
    !rol.trim_matches(es_espacio).is_empty() && !ALUMNO.is_match(rol)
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

/// MIeL muestra `---` cuando un dato todavía no existe.
fn opcional(celda: ElementRef) -> Option<String> {
    let valor = texto(Some(celda));
    (!valor.is_empty() && !valor.chars().all(|c| c == '-')).then_some(valor)
}

/// Fecha en el formato de la app, o el texto tal cual si MIeL lo escribe de otra forma.
fn fecha_o_texto(celda: ElementRef) -> Option<String> {
    opcional(celda).map(|valor| fecha_de_miel(&valor).unwrap_or(valor))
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
