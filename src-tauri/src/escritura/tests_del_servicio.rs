//! `Escritura` con un MIeL y una base de mentira: qué se revisa antes de mandar, qué sale, cómo se comprueba en la
//! bandeja de enviados y que nada salga dos veces.

use std::collections::VecDeque;
use std::sync::Arc;

use tokio::sync::Notify;

use super::*;
use crate::paginas::ErrorDePagina;
use crate::sesion::ErrorDeMiel;

const REDACTAR: &str = include_str!("../../../fixtures/miel/redactar.html");
const MENSAJE: &str = include_str!("../../../fixtures/miel/mensaje.html");

/// Qué pasa al mandar un mensaje: si llega a la bandeja de enviados y qué responde MIeL.
struct AlMandar {
    llega: bool,
    responde: Result<(), ErrorDePedido>,
}

const LLEGA: AlMandar = AlMandar { llega: true, responde: Ok(()) };

/// Un MIeL de mentira: responde las páginas de prueba (o la página de ingreso mientras la sesión está vencida),
/// guarda en su bandeja de enviados lo que se le manda y anota lo que se le pide.
#[derive(Default)]
struct Falso {
    pedidos: Mutex<Vec<String>>,
    /// Lo que se mandó: la dirección y los campos.
    mandados: Mutex<Vec<(String, Vec<(String, String)>)>>,
    vencida: Mutex<bool>,
    /// Si retomar la sesión anda.
    retoma: bool,
    /// Lo que devuelve el formulario de respuesta en vez del de la página de prueba.
    respuesta: Option<Option<Respuesta>>,
    /// La bandeja de enviados, del más nuevo al más viejo: número y texto.
    bandeja: Mutex<Vec<(String, String)>>,
    /// Lo que pasa con cada mensaje que se manda, en orden; si no hay nada cargado, llega.
    al_mandar: Mutex<VecDeque<AlMandar>>,
    /// La bandeja de enviados no se puede leer.
    sin_bandeja: Mutex<bool>,
    /// Si está, cada envío espera este aviso antes de responder.
    trabado: Option<Arc<Notify>>,
}

impl Falso {
    fn con_la_bandeja(mensajes: &[(&str, &str)]) -> Falso {
        let bandeja = mensajes.iter().map(|(id, texto)| (id.to_string(), texto.to_string())).collect();
        Falso { bandeja: Mutex::new(bandeja), ..Falso::default() }
    }

    fn leer<T>(&self, que: &str, leer: impl FnOnce() -> T) -> Result<T, ErrorDeLectura> {
        self.pedidos.lock().unwrap().push(que.into());
        if *self.vencida.lock().unwrap() {
            return Err(ErrorDeLectura::Pagina(ErrorDePagina::SinSesion));
        }
        Ok(leer())
    }

    async fn mandar(&self, que: &str, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.pedidos.lock().unwrap().push(que.into());
        if let Some(trabado) = &self.trabado {
            trabado.notified().await;
        }
        let html = String::from_utf8(BASE64_STANDARD.decode(campo(&subida.campos, "texto")).unwrap()).unwrap();
        let texto = html.replace("<p>", "").replace("</p>", "\n").replace("&nbsp;", " ");
        self.mandados.lock().unwrap().push((format!("{que} {comision_id}"), subida.campos));
        let AlMandar { llega, responde } = self.al_mandar.lock().unwrap().pop_front().unwrap_or(LLEGA);
        if llega {
            let mut bandeja = self.bandeja.lock().unwrap();
            let id = (70700 + bandeja.len()).to_string();
            bandeja.insert(0, (id, texto));
        }
        responde
    }
}

impl PaginasDeEscritura for Falso {
    async fn docentes(&self, _: &str) -> Result<Vec<Docente>, ErrorDeLectura> {
        self.leer("redactar", || crate::paginas::formulario_de_redactar(REDACTAR).unwrap())
    }

    async fn formulario_de_respuesta(&self, _: &str, _: &str) -> Result<Option<Respuesta>, ErrorDeLectura> {
        self.leer("mensaje", || self.respuesta.clone().unwrap_or_else(|| crate::paginas::formulario_de_respuesta(MENSAJE).unwrap()))
    }

    async fn responder(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.mandar("responder", comision_id, subida).await
    }

    async fn redactar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.mandar("enviar", comision_id, subida).await
    }

    async fn enviados(&self, _: &str) -> Result<Vec<MensajeEnviado>, ErrorDeLectura> {
        if *self.sin_bandeja.lock().unwrap() {
            self.pedidos.lock().unwrap().push("enviados".into());
            return Err(ErrorDeLectura::Pedido(ErrorDePedido::Miel(ErrorDeMiel::SinRespuesta)));
        }
        self.leer("enviados", || {
            let bandeja = self.bandeja.lock().unwrap();
            let fila = |id: &String| MensajeEnviado { id: id.clone(), fecha: "2026-12-03".into(), destinatario: "Docente, Ana".into(), asunto: "Consulta".into() };
            bandeja.iter().map(|(id, _)| fila(id)).collect()
        })
    }

    async fn enviado(&self, _: &str, id: &str) -> Result<MensajeEnviadoCompleto, ErrorDeLectura> {
        self.leer("enviado", || {
            let bandeja = self.bandeja.lock().unwrap();
            let texto = bandeja.iter().find(|(otro, _)| otro == id).map(|(_, texto)| texto.clone()).unwrap();
            MensajeEnviadoCompleto { id: id.into(), asunto: "Consulta".into(), para: "Docente, Ana".into(), fecha: "2026-12-03T10:00:00".into(), texto }
        })
    }

    async fn retomar_la_sesion(&self) -> bool {
        self.pedidos.lock().unwrap().push("retomar".into());
        if self.retoma {
            *self.vencida.lock().unwrap() = false;
        }
        self.retoma
    }
}

/// La base de mentira: se sigue la 1001, y en ella está guardado el mensaje 70002. Lo sin confirmar se comparte
/// entre los `Escritura` armados con la misma, como si se cerrara y se volviera a abrir la app.
#[derive(Clone, Default)]
struct Base(Arc<Mutex<HashMap<String, SinConfirmar>>>);

impl AlrededorDeLaEscritura for Base {
    fn seguida(&self, comision_id: &str) -> Result<bool, String> {
        Ok(comision_id == "1001")
    }

    fn mensaje_guardado(&self, comision_id: &str, mensaje_id: &str) -> Result<bool, String> {
        Ok(comision_id == "1001" && mensaje_id == "70002")
    }

    fn sin_confirmar(&self, comision_id: &str) -> Result<Option<SinConfirmar>, String> {
        Ok(self.0.lock().unwrap().get(comision_id).cloned())
    }

    fn anotar_sin_confirmar(&self, comision_id: &str, pendiente: Option<&SinConfirmar>) -> Result<(), String> {
        let mut guardados = self.0.lock().unwrap();
        match pendiente {
            Some(pendiente) => guardados.insert(comision_id.into(), pendiente.clone()),
            None => guardados.remove(comision_id),
        };
        Ok(())
    }
}

fn escritura(falso: Falso) -> Escritura<Falso, Base> {
    Escritura::new(falso, Base::default())
}

fn pedidos(e: &Escritura<Falso, Base>) -> Vec<String> {
    e.paginas.pedidos.lock().unwrap().clone()
}

fn olvidar_los_pedidos(e: &Escritura<Falso, Base>) {
    e.paginas.pedidos.lock().unwrap().clear();
}

fn mandados(e: &Escritura<Falso, Base>) -> Vec<(String, Vec<(String, String)>)> {
    e.paginas.mandados.lock().unwrap().clone()
}

fn respuesta(comision_id: &str, mensaje_id: &str) -> PedidoDeRespuesta {
    PedidoDeRespuesta { comision_id: comision_id.into(), mensaje_id: mensaje_id.into(), texto: "Gracias, Ana.".into(), mandar_igual: false }
}

fn mensaje(comision_id: &str, tipo: &str, id: &str) -> PedidoDeMensaje {
    con_texto(comision_id, tipo, id, "Hola.")
}

fn con_texto(comision_id: &str, tipo: &str, id: &str, texto: &str) -> PedidoDeMensaje {
    PedidoDeMensaje {
        comision_id: comision_id.into(),
        destinatario: Destinatario { tipo: tipo.into(), id: id.into() },
        asunto: "Consulta".into(),
        texto: texto.into(),
        mandar_igual: false,
    }
}

/// Un número de confirmación distinto para cada envío.
fn token(n: u8) -> String {
    format!("00000000-0000-4000-8000-0000000000{n:02}")
}

fn enviado(id: &str) -> Resultado<ResultadoDeMensaje> {
    Ok(ResultadoDeMensaje::Enviado { en_miel: MensajeEnMiel { id: id.into(), fecha: "2026-12-03T10:00:00".into() } })
}

fn sin_confirmar(detalle: &str) -> Resultado<ResultadoDeMensaje> {
    Ok(ResultadoDeMensaje::SinConfirmar { detalle: detalle.into() })
}

fn campo<'a>(campos: &'a [(String, String)], nombre: &str) -> &'a str {
    campos.iter().find(|(n, _)| n == nombre).map(|(_, v)| v.as_str()).unwrap()
}

#[tokio::test]
async fn los_docentes_salen_de_redactar_y_solo_en_una_comision_que_se_sigue() {
    let e = escritura(Falso::default());

    let docentes = e.docentes("1001").await.unwrap();
    assert_eq!(docentes.iter().map(|d| d.nombre.as_str()).collect::<Vec<_>>(), ["Todos los tutores", "Docente, Ana", "AYUDANTE, BRUNO"]);

    let error = "Solo se les puede escribir a los docentes de una materia que se sigue";
    assert_eq!(e.docentes("1002").await, Err(error.into()));
    assert_eq!(pedidos(&e), ["redactar"]);
}

#[tokio::test]
async fn el_mensaje_nuevo_sale_y_se_encuentra_entre_los_nuevos_de_la_bandeja_de_enviados() {
    let e = escritura(Falso::con_la_bandeja(&[("70601", "Otro mensaje")]));

    assert_eq!(e.redactar(mensaje("1001", "tutor", "502"), token(1)).await, enviado("70701"));

    // Redactar, lo que había en enviados, el envío, y enviados otra vez para abrir solo el nuevo.
    assert_eq!(pedidos(&e), ["redactar", "enviados", "enviar", "enviados", "enviado"]);
    let mandados = mandados(&e);
    assert_eq!(mandados[0].0, "enviar 1001");
    assert_eq!((campo(&mandados[0].1, "tutor[]"), campo(&mandados[0].1, "asunto")), ("502", "Consulta"));
    assert!(!e.en_curso());
}

#[tokio::test]
async fn a_todos_los_docentes_va_con_tutores_y_0() {
    let e = escritura(Falso::default());

    assert!(matches!(e.redactar(mensaje("1001", "tutores", "0"), token(1)).await, Ok(ResultadoDeMensaje::Enviado { .. })));

    assert_eq!(campo(&mandados(&e)[0].1, "tutores[]"), "0");
}

#[tokio::test]
async fn con_la_sesion_vencida_vuelve_a_entrar_una_sola_vez_antes_de_mandar() {
    let e = escritura(Falso { vencida: Mutex::new(true), retoma: true, ..Falso::default() });

    e.redactar(mensaje("1001", "tutor", "501"), token(1)).await.unwrap();

    assert_eq!(pedidos(&e)[..4], ["redactar", "retomar", "redactar", "enviados"]);
}

#[tokio::test]
async fn si_no_puede_volver_a_entrar_o_leer_la_bandeja_de_enviados_no_manda_nada() {
    let e = escritura(Falso { vencida: Mutex::new(true), ..Falso::default() });
    assert!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await.is_err());
    assert!(e.responder(respuesta("1001", "70002"), token(2)).await.is_err());
    assert!(mandados(&e).is_empty());

    let e = escritura(Falso { sin_bandeja: Mutex::new(true), ..Falso::default() });
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, Err("MIeL no respondió en 30 segundos".into()));
    assert!(mandados(&e).is_empty());
}

#[tokio::test]
async fn no_manda_a_quien_no_figura_como_docente_en_redactar_ni_fuera_de_una_comision_que_se_sigue() {
    let e = escritura(Falso::default());

    let no_docente = "El destinatario no es docente de la materia";
    assert_eq!(e.redactar(mensaje("1001", "tutor", "503"), token(1)).await, Err(no_docente.into()));
    assert_eq!(e.redactar(mensaje("1001", "alumno", "9001"), token(2)).await, Err(no_docente.into()));
    assert!(e.redactar(mensaje("1002", "tutor", "501"), token(3)).await.is_err());

    assert!(mandados(&e).is_empty());
}

#[tokio::test]
async fn la_respuesta_vuelve_a_abrir_el_mensaje_va_a_quien_lo_escribio_y_se_comprueba() {
    let e = escritura(Falso::default());

    assert_eq!(e.responder(respuesta("1001", "70002"), token(1)).await, enviado("70700"));

    assert_eq!(pedidos(&e), ["mensaje", "enviados", "responder", "enviados", "enviado"]);
    let mandados = mandados(&e);
    assert_eq!(mandados[0].0, "responder 1001");
    assert_eq!((campo(&mandados[0].1, "respondeA"), campo(&mandados[0].1, "tutor[]")), ("70002", "501"));
}

#[tokio::test]
async fn no_responde_un_mensaje_que_no_esta_guardado_ni_fuera_de_una_comision_que_se_sigue() {
    let e = escritura(Falso::default());

    let error = "Ese mensaje no está en la bandeja de entrada de la materia";
    assert_eq!(e.responder(respuesta("1001", "70003"), token(1)).await, Err(error.into()));
    assert!(e.responder(respuesta("1002", "70002"), token(2)).await.is_err());

    assert!(pedidos(&e).is_empty());
}

#[tokio::test]
async fn no_responde_si_miel_no_lo_deja_muestra_otro_mensaje_o_lo_escribio_un_alumno() {
    let destinatario = |tipo: &str| Destinatario { tipo: tipo.into(), id: "9001".into() };
    let casos = [
        (None, "MIeL no deja responder ese mensaje"),
        (Some(Respuesta { responde_a: "70009".into(), destinatario: destinatario("tutor") }), "MIeL mostró otro mensaje"),
        (Some(Respuesta { responde_a: "70002".into(), destinatario: destinatario("alumno") }), "Solo se les puede responder a los docentes"),
    ];
    for (respuesta_en_miel, error) in casos {
        let e = escritura(Falso { respuesta: Some(respuesta_en_miel), ..Falso::default() });
        assert_eq!(e.responder(respuesta("1001", "70002"), token(1)).await, Err(error.into()));
        assert!(mandados(&e).is_empty(), "{error}");
    }
}

#[tokio::test]
async fn si_el_freno_no_lo_deja_salir_no_salio_y_no_se_busca() {
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Err(ErrorDePedido::Frenado("Se detuvo todo".into())) });

    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, Err("Se detuvo todo".into()));

    assert_eq!(pedidos(&e), ["redactar", "enviados", "enviar"]);
    // No quedó nada por buscar: el próximo sale sin revisar antes.
    assert!(e.alrededor.0.lock().unwrap().is_empty());
    olvidar_los_pedidos(&e);
    e.redactar(mensaje("1001", "tutor", "501"), token(2)).await.unwrap();
    assert_eq!(pedidos(&e), ["redactar", "enviados", "enviar", "enviados", "enviado"]);
}

#[tokio::test]
async fn no_se_pudo_conectar_puede_llegar_con_el_mensaje_ya_mandado_asi_que_se_lo_busca() {
    // El envío llegó y falló la redirección que sigue: figura.
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: true, responde: Err(ErrorDePedido::Miel(ErrorDeMiel::Red)) });
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, enviado("70700"));

    // No llegó: queda sin confirmar, no como rechazo.
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Err(ErrorDePedido::Miel(ErrorDeMiel::Red)) });
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, sin_confirmar("No se pudo conectar con MIeL"));
    assert_eq!(pedidos(&e), ["redactar", "enviados", "enviar", "enviados"]);
}

#[tokio::test]
async fn si_miel_no_responde_pero_el_mensaje_figura_salio() {
    let e = escritura(Falso::default());
    let no_responde = ErrorDePedido::Miel(ErrorDeMiel::SubidaSinRespuesta);
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: true, responde: Err(no_responde) });

    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, enviado("70700"));
}

#[tokio::test]
async fn si_no_figura_queda_sin_confirmar_y_antes_de_volver_a_mandar_se_lo_busca() {
    let e = escritura(Falso::default());
    let no_responde = ErrorDePedido::Miel(ErrorDeMiel::SubidaSinRespuesta);
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Err(no_responde) });

    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, sin_confirmar("MIeL no respondió en 60 segundos"));

    // Al intentarlo de nuevo se lo busca y no está: puede haber llegado sin que se lo reconozca, así que no sale.
    olvidar_los_pedidos(&e);
    let anterior = "Un mensaje igual quedó sin confirmar y no aparece en la bandeja de enviados de MIeL";
    let resultado = Ok(ResultadoDeMensaje::AnteriorSinEncontrar { detalle: anterior.into() });
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(2)).await, resultado);
    assert_eq!(pedidos(&e), ["redactar", "enviados"]);
    assert_eq!(mandados(&e).len(), 1);

    // Sale recién si la persona pide mandarlo igual.
    olvidar_los_pedidos(&e);
    let igual = PedidoDeMensaje { mandar_igual: true, ..mensaje("1001", "tutor", "501") };
    assert_eq!(e.redactar(igual, token(3)).await, enviado("70700"));
    assert_eq!(pedidos(&e), ["redactar", "enviados", "enviados", "enviar", "enviados", "enviado"]);
    assert_eq!(mandados(&e).len(), 2);
    assert!(e.alrededor.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn queda_anotado_antes_de_mandar_por_si_la_app_se_corta_en_el_medio() {
    let trabado = Arc::new(Notify::new());
    let e = escritura(Falso { trabado: Some(trabado.clone()), ..Falso::default() });

    let (resultado, ()) = tokio::join!(e.redactar(mensaje("1001", "tutor", "501"), token(1)), async {
        tokio::task::yield_now().await;
        // Saliendo: ya está anotado, con lo que había en enviados.
        let anotado = e.alrededor.0.lock().unwrap().get("1001").cloned().unwrap();
        assert_eq!((anotado.destino.as_str(), anotado.texto.as_str()), ("tutor 501: Consulta", "Hola."));
        trabado.notify_one();
    });

    // Encontrado, se olvida.
    assert_eq!(resultado, enviado("70700"));
    assert!(e.alrededor.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn si_llego_tarde_el_mismo_texto_no_se_vuelve_a_mandar() {
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Ok(()) });
    let pendiente = "MIeL recibió el mensaje, pero todavía no figura en la bandeja de enviados";
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, sin_confirmar(pendiente));

    // Aparece después en la bandeja.
    e.paginas.bandeja.lock().unwrap().insert(0, ("70700".into(), "Hola.".into()));

    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(2)).await, enviado("70700"));
    assert_eq!(mandados(&e).len(), 1);
}

#[tokio::test]
async fn si_el_anterior_llego_tarde_y_ahora_es_otro_texto_sale_el_nuevo() {
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Ok(()) });
    e.redactar(mensaje("1001", "tutor", "501"), token(1)).await.unwrap();
    e.paginas.bandeja.lock().unwrap().insert(0, ("70700".into(), "Hola.".into()));

    assert_eq!(e.redactar(con_texto("1001", "tutor", "501", "Otra cosa."), token(2)).await, enviado("70701"));
    assert_eq!(mandados(&e).len(), 2);
}

#[tokio::test]
async fn el_mismo_texto_a_otra_persona_o_con_otro_asunto_sale_aunque_el_anterior_haya_llegado_tarde() {
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Ok(()) });
    e.redactar(con_texto("1001", "tutor", "501", "Gracias, Ana."), token(1)).await.unwrap();
    e.paginas.bandeja.lock().unwrap().insert(0, ("70700".into(), "Gracias, Ana.".into()));

    // La respuesta a un mensaje con el mismo texto no es el mensaje nuevo que llegó tarde: sale.
    assert_eq!(e.responder(respuesta("1001", "70002"), token(2)).await, enviado("70701"));
    assert_eq!(mandados(&e).len(), 2);

    // Ni a otro docente, ni con otro asunto.
    for (n, pedido) in [(3, con_texto("1001", "tutor", "502", "Hola.")), (5, PedidoDeMensaje { asunto: "Otra consulta".into(), ..mensaje("1001", "tutor", "501") })] {
        e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Ok(()) });
        e.redactar(mensaje("1001", "tutor", "501"), token(n)).await.unwrap();
        let id = (70700 + e.paginas.bandeja.lock().unwrap().len()).to_string();
        e.paginas.bandeja.lock().unwrap().insert(0, (id, "Hola.".into()));

        assert!(matches!(e.redactar(pedido, token(n + 1)).await, Ok(ResultadoDeMensaje::Enviado { .. })));
    }
    assert_eq!(mandados(&e).len(), 6);
}

#[tokio::test]
async fn lo_sin_confirmar_sigue_anotado_aunque_se_cierre_la_app() {
    let base = Base::default();
    let e = Escritura::new(Falso::default(), base.clone());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Ok(()) });
    e.redactar(mensaje("1001", "tutor", "501"), token(1)).await.unwrap();

    // Otra vez abierta, con el mensaje que llegó tarde ya en la bandeja: no sale de nuevo.
    let de_nuevo = Escritura::new(Falso::con_la_bandeja(&[("70700", "Hola.")]), base.clone());
    assert_eq!(de_nuevo.redactar(mensaje("1001", "tutor", "501"), token(2)).await, enviado("70700"));
    assert!(mandados(&de_nuevo).is_empty());
    assert!(base.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn al_cerrar_se_espera_al_mensaje_que_esta_saliendo() {
    let trabado = Arc::new(Notify::new());
    let e = escritura(Falso { trabado: Some(trabado.clone()), ..Falso::default() });
    e.al_cerrar().await;

    let cerrado = Mutex::new(false);
    let (resultado, (), ()) = tokio::join!(
        e.redactar(mensaje("1001", "tutor", "501"), token(1)),
        async {
            e.al_cerrar().await;
            *cerrado.lock().unwrap() = true;
        },
        async {
            tokio::task::yield_now().await;
            assert!(!*cerrado.lock().unwrap());
            trabado.notify_one();
        }
    );
    assert_eq!(resultado, enviado("70700"));
    assert!(*cerrado.lock().unwrap());
}

#[tokio::test]
async fn solo_se_recuerdan_las_ultimas_confirmaciones() {
    let e = escritura(Falso::default());
    for n in 1..=21 {
        e.redactar(mensaje("1001", "tutor", "501"), token(n)).await.unwrap();
    }
    assert_eq!(mandados(&e).len(), 21);
    // La más nueva sigue: no sale de nuevo. La primera ya se olvidó.
    e.redactar(mensaje("1001", "tutor", "501"), token(21)).await.unwrap();
    assert_eq!(mandados(&e).len(), 21);
    e.redactar(mensaje("1001", "tutor", "501"), token(1)).await.unwrap();
    assert_eq!(mandados(&e).len(), 22);
}

#[tokio::test]
async fn si_no_se_puede_revisar_la_bandeja_no_deja_volver_a_mandar() {
    let e = escritura(Falso::default());
    e.paginas.al_mandar.lock().unwrap().push_back(AlMandar { llega: false, responde: Ok(()) });
    e.redactar(mensaje("1001", "tutor", "501"), token(1)).await.unwrap();
    *e.paginas.sin_bandeja.lock().unwrap() = true;

    let error = "Antes de volver a mandar hay que revisar la bandeja de enviados, y no se pudo: MIeL no respondió en 30 segundos";
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(2)).await, Err(error.into()));
    assert_eq!(mandados(&e).len(), 1);

    // Cuando se puede revisar, se busca igual antes de mandar.
    *e.paginas.sin_bandeja.lock().unwrap() = false;
    olvidar_los_pedidos(&e);
    e.redactar(PedidoDeMensaje { mandar_igual: true, ..mensaje("1001", "tutor", "501") }, token(3)).await.unwrap();
    assert_eq!(pedidos(&e)[..3], ["redactar", "enviados", "enviados"]);
}

#[tokio::test]
async fn el_texto_se_compara_sin_mirar_los_espacios_ni_los_parrafos_vacios() {
    assert!(mismo_texto("Hola, Ana.\n\n¿Se puede?", "Hola, Ana.\r\n\r\n¿Se puede?  "));
    assert!(mismo_texto("Hola,\u{a0}Ana.", "Hola, Ana."));
    assert!(!mismo_texto("Hola, Ana.", "Hola, Ana"));
}

#[tokio::test]
async fn la_misma_confirmacion_sale_una_vez_y_mientras_sale_no_sale_otra() {
    let trabado = Arc::new(Notify::new());
    let e = escritura(Falso { trabado: Some(trabado.clone()), ..Falso::default() });

    let (primero, otro, repetido, ()) = tokio::join!(
        e.redactar(mensaje("1001", "tutor", "501"), token(1)),
        e.redactar(mensaje("1001", "tutor", "502"), token(2)),
        e.redactar(mensaje("1001", "tutor", "501"), token(1)),
        async {
            assert!(e.en_curso());
            trabado.notify_one();
        }
    );

    assert_eq!(primero, enviado("70700"));
    assert_eq!(otro, Err("Ya está saliendo un mensaje: esperá a que termine.".into()));
    assert_eq!(repetido, primero);
    assert_eq!(mandados(&e).len(), 1);
    // Terminado, la misma confirmación devuelve lo mismo sin mandar nada, y una nueva sale.
    assert_eq!(e.redactar(mensaje("1001", "tutor", "501"), token(1)).await, primero);
    trabado.notify_one();
    assert_eq!(e.redactar(mensaje("1001", "tutor", "502"), token(3)).await, enviado("70701"));
    assert_eq!(mandados(&e).len(), 2);
}

#[test]
fn lo_que_se_manda_se_reconoce_al_leerlo_de_la_pagina_del_enviado() {
    let texto = "Hola, Ana.\n\n¿El TP 1 se entrega en grupos de tres? <no> & sí\nGracias.";
    let pagina = include_str!("../../../fixtures/miel/enviado.html");
    let inicio = pagina.find("<div class=\"w3-section contrastify\">").unwrap() + "<div class=\"w3-section contrastify\">".len();
    let fin = inicio + pagina[inicio..].find("</div>").unwrap();
    let con_el_mandado = format!("{}{}{}", &pagina[..inicio], texto_en_html(texto), &pagina[fin..]);

    let leido = crate::paginas::enviado(&con_el_mandado).unwrap();

    assert!(mismo_texto(&leido.texto, texto), "{:?}", leido.texto);
}
