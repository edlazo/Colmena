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
