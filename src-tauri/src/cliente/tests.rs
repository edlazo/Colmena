//! Los casos de `tests/miel-client.test.ts` para entrar y entregar, los de `tests/auth-service.test.ts` sobre
//! la portada y los pedidos que salen, y las páginas que lee la vuelta.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};

use chrono::{Local, TimeZone};

use super::*;
use crate::freno::{AlmacenDelFreno, DatosDelFreno, Freno};
use crate::sesion::ErrorDeMiel;

struct SinGuardar;

impl AlmacenDelFreno for SinGuardar {
    fn cargar(&self) -> Option<DatosDelFreno> {
        None
    }

    fn guardar(&self, _: &DatosDelFreno) -> io::Result<()> {
        Ok(())
    }
}

/// Un MIeL de mentira: responde en orden lo que se le cargue y anota lo que le piden. Una navegación
/// que responde bien deja la página abierta, como en Chrome.
#[derive(Default)]
struct Falso {
    pedidos: Arc<Mutex<Vec<Pedido>>>,
    respuestas: VecDeque<(u16, &'static str)>,
    pagina: Option<String>,
}

impl Canal for Falso {
    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel> {
        self.pedidos.lock().unwrap().push(pedido.clone());
        let (estado, cuerpo) = self.respuestas.pop_front().ok_or(ErrorDeMiel::Red)?;
        if pedido.ajax.is_none() && (200..300).contains(&estado) {
            self.pagina = Some(pedido.ruta.clone());
        }
        // Una bajada trae los bytes, como la sesión de verdad.
        if pedido.bajada {
            return Ok(Respuesta { estado, cuerpo: String::new(), bytes: Some(cuerpo.as_bytes().to_vec()) });
        }
        Ok(Respuesta { estado, cuerpo: cuerpo.into(), bytes: None })
    }

    fn hay_pagina_abierta(&self) -> bool {
        self.pagina.is_some()
    }
}

fn cliente(pagina: Option<&str>, respuestas: Vec<(u16, &'static str)>) -> (ClienteMiel<Falso>, Arc<Mutex<Vec<Pedido>>>) {
    let falso = Falso { respuestas: respuestas.into(), pagina: pagina.map(str::to_string), ..Falso::default() };
    let pedidos = falso.pedidos.clone();
    let reloj = Box::new(|| Local.with_ymd_and_hms(2026, 10, 14, 10, 0, 0).unwrap());
    let freno = Arc::new(Mutex::new(Freno::abrir(Box::new(SinGuardar), reloj, Box::new(|_| {}))));
    (ClienteMiel::new(SesionFrenada::new(falso, freno)), pedidos)
}

/// Un cliente con la portada ya abierta, que responde `cuerpo` con `estado`.
fn respondiendo(estado: u16, cuerpo: &'static str) -> ClienteMiel<Falso> {
    cliente(Some("/"), vec![(estado, cuerpo)]).0
}

fn rutas(pedidos: &Arc<Mutex<Vec<Pedido>>>) -> Vec<String> {
    pedidos.lock().unwrap().iter().map(|p| p.ruta.split('?').next().unwrap().to_string()).collect()
}

#[tokio::test]
async fn interpreta_el_estado_del_inicio_de_sesion() {
    let casos = [
        (r#"{"estado":0}"#, ResultadoDeIngreso::Aceptado),
        (r#"{"estado":1}"#, ResultadoDeIngreso::Rechazado),
        (r#"{"estado":2}"#, ResultadoDeIngreso::Rechazado),
        (r#"{"estado":3}"#, ResultadoDeIngreso::Bloqueado),
        (r#"{"estado":"0"}"#, ResultadoDeIngreso::Aceptado),
    ];
    for (cuerpo, esperado) in casos {
        assert_eq!(respondiendo(200, cuerpo).ingresar("u", "c").await, Ok(esperado), "{cuerpo}");
    }
}

#[tokio::test]
async fn falla_ante_una_respuesta_inesperada_al_entrar() {
    for (estado, cuerpo) in [(200, r#"{"estado":9}"#), (200, "<html>mantenimiento</html>"), (200, "{}"), (503, "")] {
        let resultado = respondiendo(estado, cuerpo).ingresar("u", "c").await;
        assert!(matches!(resultado, Err(ErrorDePedido::Inesperada(_))), "{estado} {cuerpo}: {resultado:?}");
    }
    let resultado = respondiendo(503, "").ingresar("u", "c").await;
    assert_eq!(resultado, Err(ErrorDePedido::Inesperada("El inicio de sesión respondió 503".into())));
}

#[tokio::test]
async fn la_consulta_de_sesion_lee_1_y_0_y_falla_ante_cualquier_otra_cosa() {
    assert_eq!(respondiendo(200, "1").sesion_viva().await, Ok(true));
    assert_eq!(respondiendo(200, "0\n").sesion_viva().await, Ok(false));
    assert!(matches!(respondiendo(200, "<html>").sesion_viva().await, Err(ErrorDePedido::Inesperada(_))));
    assert!(matches!(respondiendo(500, "1").sesion_viva().await, Err(ErrorDePedido::Inesperada(_))));
}

#[tokio::test]
async fn carga_la_portada_antes_del_formulario_y_marca_mantener_sesion_activa() {
    let (mut cliente, pedidos) = cliente(None, vec![(200, "<html></html>"), (200, r#"{"estado":0}"#)]);

    assert_eq!(cliente.ingresar("alumno", "correcta").await, Ok(ResultadoDeIngreso::Aceptado));

    assert_eq!(rutas(&pedidos), ["/", RUTA_DE_INGRESO]);
    let ingreso = pedidos.lock().unwrap()[1].clone();
    assert_eq!((ingreso.metodo, ingreso.ajax), (Metodo::Post, Some(Ajax::Json)));
    let campos: Vec<(&str, &str)> = ingreso.formulario.as_ref().unwrap().iter().map(|(c, v)| (c.as_str(), v.as_str())).collect();
    assert_eq!(campos, [("usuario", "alumno"), ("clave", "correcta"), ("recordar", "on")]);
}

#[tokio::test]
async fn si_la_portada_no_carga_no_envia_el_formulario() {
    let (mut cliente, pedidos) = cliente(None, vec![(503, ""), (200, r#"{"estado":0}"#)]);

    let resultado = cliente.ingresar("alumno", "correcta").await;

    assert_eq!(resultado, Err(ErrorDePedido::Inesperada("La portada de MIeL respondió 503".into())));
    assert_eq!(rutas(&pedidos), ["/"]);
}

#[tokio::test]
async fn al_reabrir_la_app_abre_la_portada_y_consulta_y_con_la_portada_abierta_no_la_vuelve_a_cargar() {
    let (mut cliente, pedidos) = cliente(None, vec![(200, "<html></html>"), (200, "1"), (200, "1")]);

    assert_eq!(cliente.sesion_viva().await, Ok(true));
    assert_eq!(cliente.sesion_viva().await, Ok(true));

    assert_eq!(rutas(&pedidos), ["/", SESION_VIVA, SESION_VIVA]);
    // El sitio agrega la hora a la consulta para que no quede en la caché.
    assert!(pedidos.lock().unwrap()[1].ruta.starts_with("/principal/event/isLogged/?_="));
}

#[tokio::test]
async fn sin_conexion_es_un_error_de_red() {
    let (mut cliente, _) = cliente(None, vec![]);
    assert_eq!(cliente.ingresar("alumno", "correcta").await, Err(ErrorDePedido::Miel(ErrorDeMiel::Red)));
}

#[tokio::test]
async fn el_freno_no_deja_salir_un_tercer_inicio_de_sesion_en_la_hora() {
    let estado_cero = (200, r#"{"estado":0}"#);
    let (mut cliente, pedidos) = cliente(Some("/"), vec![estado_cero, estado_cero, estado_cero]);
    cliente.ingresar("alumno", "correcta").await.unwrap();
    cliente.ingresar("alumno", "correcta").await.unwrap();

    let resultado = cliente.ingresar("alumno", "correcta").await;

    assert!(matches!(resultado, Err(ErrorDePedido::Frenado(motivo)) if motivo.contains("inicios de sesión en una hora")));
    assert_eq!(pedidos.lock().unwrap().len(), 2);
}

#[test]
fn lee_el_estado_como_number_de_javascript() {
    assert_eq!(estado_del_ingreso(r#"{"estado":" 1 "}"#), Some(1));
    assert_eq!(estado_del_ingreso(r#"{"estado":1.0}"#), Some(1));
    assert_eq!(estado_del_ingreso(r#"{"estado":1.5}"#), None);
    assert_eq!(estado_del_ingreso(r#"{"estado":"x"}"#), None);
    assert_eq!(estado_del_ingreso(r#"[0]"#), None);
}

macro_rules! pagina {
    ($nombre:literal) => {
        include_str!(concat!("../../../fixtures/miel/", $nombre, ".html"))
    };
}

/// Un cliente que responde una página entera, con la portada ya abierta.
fn con_la_pagina(html: &'static str) -> (ClienteMiel<Falso>, Arc<Mutex<Vec<Pedido>>>) {
    cliente(Some("/"), vec![(200, html)])
}

fn ruta(pedidos: &Arc<Mutex<Vec<Pedido>>>) -> String {
    let pedidos = pedidos.lock().unwrap();
    assert_eq!(pedidos.len(), 1);
    let pedido = &pedidos[0];
    assert_eq!((pedido.metodo, pedido.ajax, pedido.bajada), (Metodo::Get, None, false), "una navegación");
    pedido.ruta.clone()
}

#[tokio::test]
async fn cada_pagina_se_pide_en_su_direccion_de_miel_y_se_lee() {
    let cancelar = CancellationToken::new();

    let (mut c, pedidos) = con_la_pagina(pagina!("interno"));
    let principal = c.pagina_principal(&cancelar).await.unwrap();
    assert_eq!((principal.comisiones.len(), principal.nombre.as_deref()), (4, Some("PRUEBA, ALUMNO")));
    assert_eq!(ruta(&pedidos), "/principal/interno/");

    let (mut c, pedidos) = con_la_pagina(pagina!("mensajes"));
    assert_eq!(c.bandeja("1001", &cancelar).await.unwrap().mensajes.len(), 2);
    assert_eq!(ruta(&pedidos), "/mensajeria/entrada/comision/1001");

    let (mut c, pedidos) = con_la_pagina(pagina!("foro"));
    assert!(!c.temas("1001", &cancelar).await.unwrap().is_empty());
    assert_eq!(ruta(&pedidos), "/forov2/temas/comision/1001");

    let (mut c, pedidos) = con_la_pagina(pagina!("practicas"));
    assert_eq!(c.practicas("1001", &cancelar).await.unwrap().len(), 2);
    assert_eq!(ruta(&pedidos), "/portafolio/practicas/comision/1001");

    let (mut c, pedidos) = con_la_pagina(pagina!("practica"));
    assert_eq!(c.practica("1001", "90001", &cancelar).await.unwrap().len(), 3);
    assert_eq!(ruta(&pedidos), "/portafolio/entregas/comision/1001/id/90001");

    let (mut c, pedidos) = con_la_pagina(pagina!("calendario"));
    assert!(!c.calendario(&cancelar).await.unwrap().is_empty());
    assert_eq!(ruta(&pedidos), "/calendario/calendario/");

    let (mut c, pedidos) = con_la_pagina(pagina!("archivos"));
    assert_eq!(c.material("1001", &cancelar).await.unwrap().len(), 2);
    assert_eq!(ruta(&pedidos), "/contenido/archivos/comision/1001");

    let (mut c, pedidos) = con_la_pagina(pagina!("mensaje"));
    assert_eq!(c.mensaje("1001", "70002", &cancelar).await.unwrap().id, "70002");
    assert_eq!(ruta(&pedidos), "/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002");

    let (mut c, pedidos) = con_la_pagina(pagina!("tema"));
    assert_eq!(c.tema("1001", "80001", &cancelar).await.unwrap().len(), 3);
    assert_eq!(ruta(&pedidos), "/forov2/mensajes/comision/1001/tema/80001");
}

#[tokio::test]
async fn otra_respuesta_que_200_es_un_error_que_dice_que_pagina() {
    let (mut c, _) = cliente(Some("/"), vec![(404, "")]);

    let error = c.bandeja("1001", &CancellationToken::new()).await.unwrap_err();

    let esperado = ErrorDePedido::Inesperada("MIeL respondió 404 al abrir /mensajeria/entrada/comision/1001".into());
    assert_eq!(error, ErrorDeLectura::Pedido(esperado));
    assert!(!error.puede_ser_la_sesion_vencida() && !error.es_del_freno());
}

#[tokio::test]
async fn la_pagina_de_ingreso_o_una_equivocada_pueden_ser_la_sesion_vencida() {
    let ingreso = r#"<html><body><main><h1>Ingresar</h1><form id="formLogin"></form></main></body></html>"#;
    let (mut c, _) = cliente(Some("/"), vec![(200, ingreso)]);
    let error = c.calendario(&CancellationToken::new()).await.unwrap_err();
    assert_eq!(error, ErrorDeLectura::Pagina(ErrorDePagina::SinSesion));
    assert_eq!(error.mensaje(), "La sesión de MIeL venció");
    assert!(error.puede_ser_la_sesion_vencida());

    let (mut c, _) = cliente(Some("/"), vec![(200, pagina!("interno"))]);
    assert!(c.calendario(&CancellationToken::new()).await.unwrap_err().puede_ser_la_sesion_vencida());
}

#[tokio::test]
async fn un_pedido_cortado_no_sale() {
    let (mut c, pedidos) = con_la_pagina(pagina!("calendario"));
    let cancelar = CancellationToken::new();
    cancelar.cancel();

    assert_eq!(c.calendario(&cancelar).await, Err(ErrorDeLectura::Pedido(ErrorDePedido::Cancelado)));
    assert!(pedidos.lock().unwrap().is_empty());
}

#[tokio::test]
async fn el_freno_frena_la_lectura() {
    let reloj = Box::new(|| Local.with_ymd_and_hms(2026, 10, 14, 10, 0, 0).unwrap());
    let freno = Arc::new(Mutex::new(Freno::abrir(Box::new(SinGuardar), reloj, Box::new(|_| {}))));
    freno.lock().unwrap().frenar("Lo detuviste con \"Detener todo\".".into(), None);
    let falso = Falso { respuestas: vec![(200, pagina!("calendario"))].into(), pagina: Some("/".into()), ..Falso::default() };
    let mut c = ClienteMiel::new(SesionFrenada::new(falso, freno));

    assert!(c.calendario(&CancellationToken::new()).await.unwrap_err().es_del_freno());
}

/// Un cliente con la portada abierta y una vuelta empezada en su freno, para ver qué cuenta para la vuelta.
fn en_una_vuelta(respuestas: Vec<(u16, &'static str)>) -> (ClienteMiel<Falso>, Arc<Mutex<Vec<Pedido>>>, Arc<Mutex<Freno>>) {
    let falso = Falso { respuestas: respuestas.into(), pagina: Some("/".into()), ..Falso::default() };
    let pedidos = falso.pedidos.clone();
    let reloj = Box::new(|| Local.with_ymd_and_hms(2026, 10, 14, 10, 0, 0).unwrap());
    let freno = Arc::new(Mutex::new(Freno::abrir(Box::new(SinGuardar), reloj, Box::new(|_| {}))));
    freno.lock().unwrap().empezar_vuelta();
    (ClienteMiel::new(SesionFrenada::new(falso, freno.clone())), pedidos, freno)
}

fn subida() -> Subida {
    let archivo = crate::subida::ArchivoSubido { campo: "archivo".into(), nombre: "tp.pdf".into(), datos: vec![1] };
    crate::subida::armar(vec![("codPractica".into(), "90001".into())], archivo, &mut crate::vuelta::azar())
}

#[tokio::test]
async fn el_formulario_de_entrega_se_pide_como_pedido_del_usuario_para_que_no_cuente_en_la_vuelta() {
    let (mut c, pedidos, freno) = en_una_vuelta(vec![(200, pagina!("practica"))]);

    let leida = c.pagina_de_entrega("1001", "90001").await.unwrap();

    assert_eq!((leida.form.map(|f| f.cod_practica), leida.entregas), (Some("90001".to_string()), 1));
    assert_eq!(ruta(&pedidos), "/portafolio/entregas/comision/1001/id/90001");
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}

#[tokio::test]
async fn manda_la_entrega_una_sola_vez_como_pedido_del_usuario() {
    let (mut c, pedidos, freno) = en_una_vuelta(vec![(200, "<html><main><h1>Entrega de prácticas</h1></main></html>")]);
    let enviada = subida();

    c.entregar("1001", enviada.clone()).await.unwrap();

    let pedidos = pedidos.lock().unwrap();
    assert_eq!(pedidos.len(), 1);
    assert_eq!((pedidos[0].metodo, pedidos[0].ruta.as_str()), (Metodo::Post, "/portafolio/event/nuevaEntrega/comision/1001"));
    assert_eq!(pedidos[0].subida, Some(enviada));
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}

#[tokio::test]
async fn la_practica_y_la_lista_que_se_releen_para_comprobarla_salen_como_pedidos_del_usuario() {
    let (mut c, pedidos, freno) = en_una_vuelta(vec![(200, pagina!("practica")), (200, pagina!("practicas"))]);

    assert_eq!(c.practica_a_mano("1001", "90001").await.unwrap().len(), 3);
    assert_eq!(c.practicas_a_mano("1001").await.unwrap().len(), 2);

    assert_eq!(rutas(&pedidos), ["/portafolio/entregas/comision/1001/id/90001", "/portafolio/practicas/comision/1001"]);
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}

#[tokio::test]
async fn ante_un_error_de_miel_o_la_pagina_de_ingreso_la_entrega_falla_sin_volver_a_mandarla() {
    let casos = [
        ((500, ""), "MIeL respondió 500 a la entrega"),
        ((200, r#"<html><form id="formLogin"></form></html>"#), "MIeL respondió a la entrega con la página de ingreso"),
    ];
    for (respuesta, mensaje) in casos {
        let (mut c, pedidos, _) = en_una_vuelta(vec![respuesta]);
        assert_eq!(c.entregar("1001", subida()).await, Err(ErrorDePedido::Inesperada(mensaje.into())));
        assert_eq!(pedidos.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn lo_que_se_lee_para_escribir_un_mensaje_sale_como_pedido_del_usuario() {
    let respuestas = vec![(200, pagina!("mensaje")), (200, pagina!("redactar")), (200, pagina!("enviados")), (200, pagina!("enviado"))];
    let (mut c, pedidos, freno) = en_una_vuelta(respuestas);

    let respuesta = c.formulario_de_respuesta("1001", "70002").await.unwrap().unwrap();
    assert_eq!((respuesta.responde_a.as_str(), respuesta.destinatario.id.as_str()), ("70002", "501"));
    let docentes = c.docentes_para_redactar("1001").await.unwrap();
    assert_eq!(docentes.iter().map(|d| d.nombre.as_str()).collect::<Vec<_>>(), ["Todos los tutores", "Docente, Ana", "AYUDANTE, BRUNO"]);
    assert_eq!(c.enviados("1001").await.unwrap()[0].id, "70601");
    assert_eq!(c.enviado("1001", "70601").await.unwrap().para, "Docente, Ana");

    assert_eq!(
        rutas(&pedidos),
        [
            "/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002",
            "/mensajeria/redactar/comision/1001",
            "/mensajeria/salida/comision/1001",
            "/mensajeria/verSalida/comision/1001/pag/1/from/salida/id/70601",
        ]
    );
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}

fn mensaje() -> Subida {
    let todos = crate::paginas::Destinatario { tipo: "tutores".into(), id: "0".into() };
    crate::escritura::mensaje_nuevo(&todos, "Consulta", "Hola.", &mut crate::vuelta::azar())
}

#[tokio::test]
async fn responder_y_redactar_salen_una_sola_vez_a_su_direccion_como_pedidos_del_usuario() {
    let (mut c, pedidos, freno) = en_una_vuelta(vec![(200, pagina!("enviados")), (200, pagina!("enviados"))]);

    c.responder("1001", mensaje()).await.unwrap();
    c.redactar("1002", mensaje()).await.unwrap();

    let pedidos = pedidos.lock().unwrap();
    let salieron: Vec<_> = pedidos.iter().map(|p| (p.metodo, p.ruta.as_str(), p.subida.is_some())).collect();
    assert_eq!(
        salieron,
        [
            (Metodo::Post, "/mensajeria/event/enviarRespuesta/comision/1001", true),
            (Metodo::Post, "/mensajeria/event/enviarMensaje/comision/1002", true),
        ]
    );
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}

#[tokio::test]
async fn ante_un_error_de_miel_o_la_pagina_de_ingreso_el_mensaje_falla_sin_volver_a_mandarlo() {
    let casos = [
        ((500, ""), "MIeL respondió 500 al mensaje"),
        ((200, r#"<html><form id="formLogin"></form></html>"#), "MIeL respondió al mensaje con la página de ingreso"),
    ];
    for (respuesta, error) in casos {
        let (mut c, pedidos, _) = en_una_vuelta(vec![respuesta]);
        assert_eq!(c.redactar("1001", mensaje()).await, Err(ErrorDePedido::Inesperada(error.into())));
        assert_eq!(pedidos.lock().unwrap().len(), 1);
    }
}

const ARCHIVO: &str = "/contenido/event/descargarElemento/comision/1001/a/guia.pdf/id/77001";

#[tokio::test]
async fn pide_el_archivo_como_bajada_con_la_clase_que_le_pasan_y_devuelve_los_bytes() {
    let (mut c, pedidos, freno) = en_una_vuelta(vec![(200, "%PDF-1.4 guía")]);

    let bytes = c.bajar(ARCHIVO, Clase::PrimeraBajada, &CancellationToken::new()).await.unwrap();

    assert_eq!(bytes, "%PDF-1.4 guía".as_bytes());
    let pedidos = pedidos.lock().unwrap();
    assert_eq!((pedidos[0].metodo, pedidos[0].ruta.as_str(), pedidos[0].bajada), (Metodo::Get, ARCHIVO, true));
    // La primera bajada lleva su propia cuenta: no gasta la vuelta.
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}

#[tokio::test]
async fn si_llega_la_pagina_de_ingreso_en_vez_del_archivo_es_la_sesion_vencida() {
    let ingreso = "
  <!doctype html><main><h1>Ingresar</h1><form id=\"formLogin\"></form></main>";
    let mut c = respondiendo(200, ingreso);

    let err = c.bajar(ARCHIVO, Clase::Vuelta, &CancellationToken::new()).await.unwrap_err();

    assert!(matches!(err, ErrorDeLectura::Pagina(ErrorDePagina::SinSesion)), "{err:?}");
}

#[tokio::test]
async fn una_pagina_web_que_no_es_el_ingreso_se_guarda_como_archivo() {
    let apunte = "<html><body>Apunte</body></html>";

    assert_eq!(respondiendo(200, apunte).bajar(ARCHIVO, Clase::Vuelta, &CancellationToken::new()).await.unwrap(), apunte.as_bytes());
}

#[tokio::test]
async fn falla_ante_otro_estado_o_una_direccion_que_no_es_de_bajada_de_miel() {
    let cancelar = CancellationToken::new();
    let err = respondiendo(404, "").bajar(ARCHIVO, Clase::Vuelta, &cancelar).await.unwrap_err();
    assert_eq!(err.mensaje(), "MIeL respondió 404 al bajar el archivo");
    for ruta in ["/principal/interno/", "/contenido/event/descargarElemento/../../x"] {
        let (mut c, pedidos) = cliente(Some("/"), vec![(200, "%PDF")]);
        let err = c.bajar(ruta, Clase::Vuelta, &cancelar).await.unwrap_err();
        assert_eq!(err.mensaje(), "La dirección del archivo no es de MIeL", "{ruta}");
        assert!(pedidos.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn el_aviso_de_material_abierto_es_el_mismo_pedido_que_la_pagina_de_miel_como_pedido_del_usuario() {
    let (mut c, pedidos, freno) = en_una_vuelta(vec![(200, "1"), (500, "")]);

    c.marcar_abierto("1001", "70003").await.unwrap();
    let err = c.marcar_abierto("1001", "70003").await.unwrap_err();

    assert_eq!(err, ErrorDePedido::Inesperada("MIeL respondió 500 al marcar el material como visto".into()));
    let pedidos = pedidos.lock().unwrap();
    assert_eq!(pedidos[0].ruta, "/contenido/event/marcarElementoDescargadoAjax/comision/1001?id=70003");
    assert_eq!((pedidos[0].metodo, pedidos[0].ajax), (Metodo::Get, Some(Ajax::Cualquiera)));
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), crate::freno::POR_VUELTA);
}
