//! Los casos de `tests/pages.test.ts` para estas páginas, y la comparación con lo que lee la app de
//! Electron de cada página de `fixtures/miel/` (ver `tests/paginas-espejo.test.ts`).

use super::*;
use serde_json::{Value, json};

macro_rules! pagina {
    ($nombre:literal) => {
        include_str!(concat!("../../../fixtures/miel/", $nombre, ".html"))
    };
}

macro_rules! leido_por_electron {
    ($nombre:literal) => {
        serde_json::from_str::<Value>(include_str!(concat!("../../../fixtures/espejo/paginas/", $nombre, ".json"))).unwrap()
    };
}

const INGRESO: &str = r#"<html><body><main><h1>Ingresar</h1><form id="formLogin"></form></main></body></html>"#;

fn valor<T: Serialize>(dato: T) -> Value {
    serde_json::to_value(dato).unwrap()
}

#[test]
fn lee_la_pagina_principal_igual_que_electron() {
    let html = pagina!("interno");
    let leido = json!({ "nombre": nombre_de_usuario(html), "comisiones": pagina_principal(html).unwrap() });
    assert_eq!(leido, leido_por_electron!("interno"));
}

#[test]
fn lee_la_bandeja_igual_que_electron() {
    let leido = json!({ "bandeja": bandeja_de_entrada(pagina!("mensajes")).unwrap() });
    assert_eq!(leido, leido_por_electron!("mensajes"));
}

#[test]
fn lee_los_temas_del_foro_igual_que_electron() {
    let leido = json!({ "temas": temas_del_foro(pagina!("foro")).unwrap() });
    assert_eq!(leido, leido_por_electron!("foro"));
}

#[test]
fn lee_el_calendario_igual_que_electron() {
    let leido = json!({ "eventos": calendario(pagina!("calendario")).unwrap() });
    assert_eq!(leido, leido_por_electron!("calendario"));
}

#[test]
fn lee_las_practicas_igual_que_electron() {
    let leido = json!({ "practicas": practicas(pagina!("practicas")).unwrap() });
    assert_eq!(leido, leido_por_electron!("practicas"));
}

#[test]
fn lee_el_detalle_de_una_practica_igual_que_electron() {
    let html = pagina!("practica");
    let electron = leido_por_electron!("practica");
    let leido = json!({ "historial": practica(html).unwrap(), "pagina": pagina_de_entrega(html).unwrap() });
    assert_eq!(leido, electron);
    assert_eq!(valor(formulario_de_entrega(html).unwrap()), electron["pagina"]["form"]);
}

#[test]
fn lee_el_mensaje_igual_que_electron() {
    let html = pagina!("mensaje");
    let leido = json!({ "mensaje": mensaje(html).unwrap(), "respuesta": formulario_de_respuesta(html).unwrap() });
    assert_eq!(leido, leido_por_electron!("mensaje"));
}

#[test]
fn lee_redactar_igual_que_electron() {
    let leido = json!({ "docentes": formulario_de_redactar(pagina!("redactar")).unwrap() });
    assert_eq!(leido, leido_por_electron!("redactar"));
}

#[test]
fn lee_los_enviados_igual_que_electron() {
    let leido = json!({ "enviados": enviados(pagina!("enviados")).unwrap() });
    assert_eq!(leido, leido_por_electron!("enviados"));
}

#[test]
fn lee_un_enviado_igual_que_electron() {
    let leido = json!({ "enviado": enviado(pagina!("enviado")).unwrap() });
    assert_eq!(leido, leido_por_electron!("enviado"));
}

#[test]
fn lee_el_material_igual_que_electron() {
    let leido = json!({ "carpetas": material(pagina!("archivos")).unwrap() });
    assert_eq!(leido, leido_por_electron!("archivos"));
}

#[test]
fn lee_las_publicaciones_igual_que_electron() {
    let leido = json!({ "publicaciones": publicaciones(pagina!("tema")).unwrap() });
    assert_eq!(leido, leido_por_electron!("tema"));
}

/// Cambia la primera aparición de `patron`, como `replace` de JavaScript con una expresión sin `g`.
fn cambiar(html: &str, patron: &str, por: &str) -> String {
    Regex::new(patron).unwrap().replace(html, regex::NoExpand(por)).into_owned()
}

/// Formato inferido: en la muestra real ninguna práctica tenía fechas, estado ni nota.
#[test]
fn lee_fechas_estado_y_nota_de_una_practica_cuando_estan_cargados() {
    let mut valores = ["20/10/2026", "18/10/2026 21:05", "25/10/2026", "Aprobado", "8"].into_iter();
    let html = Regex::new(r#"<td class="w3-cell-middle">---</td>"#).unwrap().replace_all(pagina!("practicas"), |c: &regex::Captures| {
        valores.next().map_or_else(|| c[0].to_string(), |v| format!(r#"<td class="w3-cell-middle">{v}</td>"#))
    });
    let primera = &practicas(&html).unwrap()[0];
    let leido = [&primera.vencimiento, &primera.entrega, &primera.correccion, &primera.estado, &primera.nota].map(|v| v.as_deref());
    assert_eq!(leido, [Some("2026-10-20"), Some("2026-10-18T21:05:00"), Some("2026-10-25"), Some("Aprobado"), Some("8")]);
}

#[test]
fn nunca_guarda_los_integrantes_del_grupo() {
    let leido = serde_json::to_string(&practica(pagina!("practica")).unwrap()).unwrap();
    assert!(!leido.contains("ALUMN") && !leido.contains("10000001"));
}

#[test]
fn sin_entregas_ni_correcciones_el_historial_queda_vacio() {
    let html = cambiar(pagina!("practica"), r#"(?s)<br />\s*<div class="w3-padding correccion">.*<div class="w3-right-align">"#, "<div>");
    assert_eq!(practica(&html).unwrap(), []);
}

#[test]
fn una_entrega_individual_no_tiene_grupo() {
    let html = cambiar(pagina!("practica"), r"S&Iacute; - <strong>Grupo 03</strong>[^<]*(<br />[^<]*)*", "NO");
    assert!(matches!(&practica(&html).unwrap()[1], PasoHistorial::Entrega { grupo: None, .. }));
}

#[test]
fn una_entrega_individual_no_trae_la_casilla_ni_los_grupos() {
    let html = cambiar(pagina!("practica"), r#"(?s)<div class="w3-padding-4">\s*<label for="grupal">.*?</script>"#, "");
    let formulario = formulario_de_entrega(&html).unwrap().unwrap();
    assert_eq!((formulario.grupal, formulario.grupos), (false, vec![]));
}

#[test]
fn el_script_que_marca_la_casilla_no_alcanza_sin_la_casilla_no_es_grupal() {
    let html = cambiar(pagina!("practica"), r#"<input type="checkbox" id="grupal"[^>]*>"#, "");
    let formulario = formulario_de_entrega(&html).unwrap().unwrap();
    assert_eq!((formulario.grupal, formulario.grupos), (false, vec![]));
}

#[test]
fn si_miel_no_muestra_el_formulario_no_hay_como_entregar() {
    let html = cambiar(pagina!("practica"), r#"(?s)<form id="formNuevaEntrega".*?</form>"#, "");
    assert_eq!(formulario_de_entrega(&html), Ok(None));
    assert_eq!(pagina_de_entrega(&html).unwrap(), PaginaDeEntrega { form: None, entregas: 1 });
}

#[test]
fn si_el_formulario_se_manda_a_otra_direccion_no_se_entrega_a_ciegas() {
    let html = pagina!("practica").replace("/portafolio/event/nuevaEntrega/comision/1001", "/portafolio/event/otraCosa/comision/1001");
    let error = ErrorDePagina::Inesperada("el formulario de entrega se manda a otra dirección".into());
    assert_eq!(formulario_de_entrega(&html), Err(error));
}

#[test]
fn un_formulario_de_entrega_sin_docentes_es_un_error() {
    let html = Regex::new(r#"<option value="\d+">[^<]*</option>"#).unwrap().replace_all(pagina!("practica"), "");
    let error = ErrorDePagina::Inesperada("el formulario de entrega no trae docentes".into());
    assert_eq!(formulario_de_entrega(&html), Err(error));
}

fn respuesta(responde_a: &str, tipo: &str, id: &str) -> Option<Respuesta> {
    Some(Respuesta { responde_a: responde_a.into(), destinatario: Destinatario { tipo: tipo.into(), id: id.into() } })
}

const SIN_REMITENTE: &str = r"var remitente = \{.*\};";

#[test]
fn responder_lee_otro_tipo_de_contacto_y_un_nombre_con_punto_y_coma() {
    let html = pagina!("mensaje")
        .replace(r#""contactName":"Docente, Ana""#, r#""contactName":"Docente; Ana""#)
        .replace(r#""contactType":"tutor""#, r#""contactType":"alumno_comision""#);
    assert_eq!(formulario_de_respuesta(&html), Ok(respuesta("70002", "alumno_comision", "501")));
}

#[test]
fn responder_sin_remitente_va_al_primer_destinatario_como_el_script_de_miel() {
    let html = cambiar(pagina!("mensaje"), SIN_REMITENTE, "var remitente = null;").replace(
        "var destinatario = [];",
        r#"var destinatario = [{"contactId":502,"contactName":"AYUDANTE, BRUNO","contactType":"tutor"}];"#,
    );
    assert_eq!(formulario_de_respuesta(&html), Ok(respuesta("70002", "tutor", "502")));
}

#[test]
fn sin_formulario_o_sin_remitente_no_se_puede_responder() {
    assert_eq!(formulario_de_respuesta(pagina!("mensajes")), Ok(None));
    assert_eq!(formulario_de_respuesta(&cambiar(pagina!("mensaje"), SIN_REMITENTE, "var remitente = null;")), Ok(None));
    assert_eq!(formulario_de_respuesta(INGRESO), Err(ErrorDePagina::SinSesion));
}

#[test]
fn con_otra_direccion_o_sin_el_texto_no_se_responde_a_ciegas() {
    let html = pagina!("mensaje");
    let otra = ErrorDePagina::Inesperada("el formulario de mensajes se manda a otra dirección".into());
    assert_eq!(formulario_de_respuesta(&html.replace("event/enviarRespuesta", "event/otraCosa")), Err(otra));
    let sin_texto = ErrorDePagina::Inesperada("al formulario de mensajes le falta #textoBase64[name=texto]".into());
    assert_eq!(formulario_de_respuesta(&html.replace(r#"id="textoBase64""#, r#"id="otro""#)), Err(sin_texto));
    let roto = ErrorDePagina::Inesperada("el remitente del mensaje no se puede leer".into());
    assert_eq!(formulario_de_respuesta(&cambiar(html, SIN_REMITENTE, "var remitente = {roto};")), Err(roto));
}

#[test]
fn redactar_lee_solo_los_docentes_y_nada_de_los_alumnos() {
    let leido = serde_json::to_string(&formulario_de_redactar(pagina!("redactar")).unwrap()).unwrap();
    for dato in ["CARLA", "DIEGO", "9001", "9002"] {
        assert!(!leido.contains(dato), "{dato}");
    }
}

#[test]
fn redactar_con_otra_direccion_sin_asunto_o_sin_docentes_no_sirve() {
    let html = pagina!("redactar");
    let es_inesperada = |r: Resultado<Vec<Docente>>| matches!(r, Err(ErrorDePagina::Inesperada(_)));
    assert!(es_inesperada(formulario_de_redactar(&html.replace("event/enviarMensaje", "event/guardarBorrador"))));
    assert!(es_inesperada(formulario_de_redactar(&html.replace(r#"id="asunto""#, r#"id="otro""#))));
    let sin_docentes = Regex::new(r#"data-type="tutor(es)?""#).unwrap().replace_all(html, r#"data-type="alumno""#);
    assert!(es_inesperada(formulario_de_redactar(&sin_docentes)));
}

#[test]
fn redactar_toma_el_nombre_del_title_o_del_texto_propio_del_enlace() {
    let con_span = Regex::new(r"(</i>\s*)Docente, Ana").unwrap().replace(pagina!("redactar"), "$1<span>Docente, Ana</span>");
    assert_eq!(formulario_de_redactar(&con_span).unwrap()[1].nombre, "Docente, Ana");
    // Sin `title` y con el nombre dentro de otra etiqueta, el nombre quedaría vacío.
    let sin_nombre = con_span.replace(r#" title="Docente, Ana">"#, ">");
    let error = ErrorDePagina::Inesperada("hay un docente sin nombre".into());
    assert_eq!(formulario_de_redactar(&sin_nombre), Err(error));
}

#[test]
fn un_enviado_toma_el_numero_de_reenviar_y_no_de_un_enlace_del_texto() {
    let con_enlace = pagina!("enviado").replace(
        "<p>Gracias.</p>",
        r#"<p>Como en <a href="https://miel.unlam.edu.ar/mensajeria/redactar/comision/1001/enviado/70999">el anterior</a>.</p>"#,
    );
    assert_eq!(enviado(&con_enlace).unwrap().id, "70601");
}

#[test]
fn un_enviado_sin_para_no_sirve() {
    let html = pagina!("enviado").replace(r#"<div class="w3-text-grey">Para: Docente, Ana</div>"#, "");
    assert_eq!(enviado(&html), Err(ErrorDePagina::Inesperada("el mensaje enviado no dice a quién fue".into())));
}

#[test]
fn una_comision_sin_material_no_tiene_carpetas() {
    assert_eq!(material(r#"<main><h1>Archivos</h1><div class="w3-accordion"></div></main>"#).unwrap(), []);
}

#[test]
fn avisa_si_un_archivo_del_material_no_tiene_enlace_de_descarga_o_numero() {
    let sin_enlace = pagina!("archivos")
        .replace("/contenido/event/descargarElemento/comision/1001/a/2001%5C_programa-2026.pdf/id/70001", "/otra/cosa");
    let error = ErrorDePagina::Inesperada("un archivo del material no tiene enlace de descarga".into());
    assert_eq!(material(&sin_enlace), Err(error));
    let sin_numero = pagina!("archivos").replace(r#"data-id-archivo = "70003""#, r#"data-id-archivo = """#);
    assert_eq!(material(&sin_numero), Err(ErrorDePagina::Inesperada("hay un link del material sin número".into())));
}

#[test]
fn convierte_el_tamano_del_material_a_bytes() {
    assert_eq!(tamano_en_bytes("1.289 KB"), Some(1289 * 1024));
    assert_eq!(tamano_en_bytes("96 kb"), Some(96 * 1024));
    assert_eq!(tamano_en_bytes("1,5 MB"), Some(1572864));
    assert_eq!(tamano_en_bytes("512 B"), Some(512));
    assert_eq!(tamano_en_bytes("---"), None);
}

#[test]
fn distingue_a_los_docentes_de_los_alumnos() {
    assert!(es_docente("Tutor/a"));
    assert!(!es_docente("Alumno/a"));
    assert!(!es_docente("ALUMNO/A"));
    // Sin rol no cuenta como docente: ante la duda no se guarda la publicación.
    assert!(!es_docente(""));
    assert!(!es_docente("   "));
}

#[test]
fn el_nombre_de_la_persona_es_como_lo_escribe_miel() {
    assert_eq!(nombre_de_usuario(pagina!("interno")).as_deref(), Some("PRUEBA, ALUMNO"));
    assert_eq!(nombre_de_usuario("<main><h1>Materias activas</h1></main>"), None);
}

#[test]
fn sin_materias_la_lista_esta_vacia() {
    let vacia = r#"<main><h1 class="w3-left">Materias activas</h1><div class="curso-sortable"></div></main>"#;
    assert_eq!(pagina_principal(vacia).unwrap(), []);
}

/// Marcado confirmado con la captura del 14/10: mensajes sin leer y con adjunto.
#[test]
fn distingue_un_mensaje_sin_leer_con_adjunto_y_de_una_practica() {
    // `replace` de JavaScript cambia solo la primera aparición: acá, `replacen(.., 1)`.
    let html = pagina!("mensajes")
        .replacen("data-practica=\"0\"\n                       data-estado=\"1\"", "data-practica=\"1\"\n                       data-estado=\"0\"", 1)
        .replacen(r#"<td class="w3-right-align"></td>"#, r#"<td class="w3-right-align"><i class="material-icons">attach_file</i></td>"#, 1);
    let bandeja = bandeja_de_entrada(&html).unwrap();
    let resumen: Vec<_> = bandeja.mensajes.iter().map(|m| (m.id.as_str(), m.leido, m.adjunto, m.de_practica)).collect();
    assert_eq!(resumen, [("70002", false, true, true), ("70001", true, false, false)]);
}

#[test]
fn una_bandeja_vacia_no_es_un_error() {
    let vacia = r#"<main><h1 class="w3-left">Bandeja de Entrada</h1><p>No hay mensajes.</p></main>"#;
    assert_eq!(bandeja_de_entrada(vacia).unwrap(), BandejaDeEntrada { mensajes: vec![], paginas: 1 });
}

#[test]
fn un_evento_del_calendario_personal_no_es_de_ninguna_comision() {
    let html = pagina!("calendario").replace("<td>PROGRAMACION INICIAL (Com: 04-2300)</td>", "<td>Calendario personal</td>");
    let evento = &calendario(&html).unwrap()[1];
    assert_eq!((evento.comision_id.as_deref(), evento.curso.as_str()), (None, "Calendario personal"));
}

#[test]
fn sin_eventos_la_lista_esta_vacia() {
    let vacia = "<main><h1>Eventos</h1><h3>Eventos pr&oacute;ximos</h3><p>No hay pr&oacute;ximos eventos programados.</p></main>";
    assert_eq!(calendario(vacia).unwrap(), []);
}

/// Cada lectura, para probar lo que comparten: la página de ingreso y una página equivocada.
fn lecturas() -> Vec<(&'static str, fn(&str) -> Result<Value, ErrorDePagina>)> {
    vec![
        ("pagina_principal", |h| pagina_principal(h).map(valor)),
        ("bandeja_de_entrada", |h| bandeja_de_entrada(h).map(valor)),
        ("temas_del_foro", |h| temas_del_foro(h).map(valor)),
        ("calendario", |h| calendario(h).map(valor)),
        ("practicas", |h| practicas(h).map(valor)),
        ("practica", |h| practica(h).map(valor)),
        ("formulario_de_entrega", |h| formulario_de_entrega(h).map(valor)),
        ("pagina_de_entrega", |h| pagina_de_entrega(h).map(valor)),
        ("mensaje", |h| mensaje(h).map(valor)),
        ("publicaciones", |h| publicaciones(h).map(valor)),
        ("formulario_de_redactar", |h| formulario_de_redactar(h).map(valor)),
        ("enviados", |h| enviados(h).map(valor)),
        ("enviado", |h| enviado(h).map(valor)),
        ("material", |h| material(h).map(valor)),
    ]
}

#[test]
fn con_la_pagina_de_ingreso_avisa_que_la_sesion_vencio() {
    for (nombre, leer) in lecturas() {
        assert_eq!(leer(INGRESO), Err(ErrorDePagina::SinSesion), "{nombre}");
    }
    assert!(es_pagina_de_ingreso(INGRESO));
    assert!(!es_pagina_de_ingreso(pagina!("interno")));
}

#[test]
fn con_otra_pagina_avisa_que_no_es_la_esperada() {
    for (nombre, leer) in lecturas() {
        assert!(matches!(leer("<main><h1>Sitio en mantenimiento</h1></main>"), Err(ErrorDePagina::Inesperada(_))), "{nombre}");
        assert!(matches!(leer(""), Err(ErrorDePagina::Inesperada(_))), "{nombre}");
    }
}

#[test]
fn no_confunde_una_pagina_con_otra() {
    assert_eq!(
        bandeja_de_entrada(pagina!("interno")),
        Err(ErrorDePagina::Inesperada("se esperaba \"Bandeja de Entrada\" y llegó \"Materias activas\"".into()))
    );
    assert!(matches!(pagina_principal(pagina!("foro")), Err(ErrorDePagina::Inesperada(_))));
    assert!(matches!(practica(pagina!("practicas")), Err(ErrorDePagina::Inesperada(_))));
    assert!(matches!(formulario_de_entrega(pagina!("practicas")), Err(ErrorDePagina::Inesperada(_))));
    assert!(matches!(mensaje(pagina!("mensajes")), Err(ErrorDePagina::Inesperada(_))));
    // La lista de temas dice "Temas abiertos": no pasa por un tema.
    assert!(matches!(publicaciones(pagina!("foro")), Err(ErrorDePagina::Inesperada(_))));
    assert!(matches!(formulario_de_redactar(pagina!("mensajes")), Err(ErrorDePagina::Inesperada(_))));
    assert!(matches!(enviados(pagina!("mensajes")), Err(ErrorDePagina::Inesperada(_))));
    assert!(matches!(enviado(pagina!("mensajes")), Err(ErrorDePagina::Inesperada(_))));
}

#[test]
fn avisa_si_a_una_materia_le_falta_el_numero_de_comision() {
    let html = pagina!("interno").replace(r#"data-id="1002""#, r#"data-id="""#);
    assert_eq!(pagina_principal(&html), Err(ErrorDePagina::Inesperada("hay una materia sin número de comisión".into())));
}

#[test]
fn el_titulo_se_compara_sin_acentos_ni_mayusculas() {
    let html = r#"<main><h1>BANDEJA DE ENTRADA</h1></main>"#;
    assert!(bandeja_de_entrada(html).is_ok());
    assert!(calendario("<main><h1>Próximos eventos</h1></main>").is_ok());
}

#[test]
fn convierte_las_fechas_de_miel() {
    assert_eq!(fecha_de_miel("02/10/2026").as_deref(), Some("2026-10-02"));
    assert_eq!(fecha_de_miel("13/10/2026 13:17:23").as_deref(), Some("2026-10-13T13:17:23"));
    assert_eq!(fecha_de_miel("13/10/2026 13:17").as_deref(), Some("2026-10-13T13:17:00"));
    assert_eq!(fecha_de_miel(" 02/10/2026 ").as_deref(), Some("2026-10-02"));
    assert_eq!(fecha_de_miel("---"), None);
    assert_eq!(fecha_de_miel("mañana"), None);
}

#[test]
fn los_errores_dicen_lo_mismo_que_en_electron() {
    assert_eq!(ErrorDePagina::SinSesion.to_string(), "La sesión de MIeL venció");
    assert_eq!(ErrorDePagina::Inesperada("x".into()).to_string(), "No se pudo leer la página de MIeL: x");
}
