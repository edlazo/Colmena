//! `Escritura` con un MIeL y una base de mentira: qué se revisa antes de mandar y qué sale.

use std::sync::Mutex;

use super::*;
use crate::paginas::ErrorDePagina;

const REDACTAR: &str = include_str!("../../../fixtures/miel/redactar.html");
const MENSAJE: &str = include_str!("../../../fixtures/miel/mensaje.html");

/// Un MIeL de mentira: responde las páginas de prueba (o la página de ingreso mientras la sesión está vencida) y
/// anota lo que se le pide.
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
}

impl Falso {
    fn leer<T>(&self, que: &str, leer: impl FnOnce() -> T) -> Result<T, ErrorDeLectura> {
        self.pedidos.lock().unwrap().push(que.into());
        if *self.vencida.lock().unwrap() {
            return Err(ErrorDeLectura::Pagina(ErrorDePagina::SinSesion));
        }
        Ok(leer())
    }

    fn mandar(&self, que: &str, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.pedidos.lock().unwrap().push(que.into());
        self.mandados.lock().unwrap().push((format!("{que} {comision_id}"), subida.campos));
        Ok(())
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
        self.mandar("responder", comision_id, subida)
    }

    async fn redactar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.mandar("enviar", comision_id, subida)
    }

    async fn retomar_la_sesion(&self) -> bool {
        self.pedidos.lock().unwrap().push("retomar".into());
        if self.retoma {
            *self.vencida.lock().unwrap() = false;
        }
        self.retoma
    }
}

/// La base de mentira: se sigue la 1001, y en ella está guardado el mensaje 70002.
struct Base;

impl AlrededorDeLaEscritura for Base {
    fn seguida(&self, comision_id: &str) -> Result<bool, String> {
        Ok(comision_id == "1001")
    }

    fn mensaje_guardado(&self, comision_id: &str, mensaje_id: &str) -> Result<bool, String> {
        Ok(comision_id == "1001" && mensaje_id == "70002")
    }
}

fn escritura(falso: Falso) -> Escritura<Falso, Base> {
    Escritura::new(falso, Base)
}

fn pedidos(e: &Escritura<Falso, Base>) -> Vec<String> {
    e.paginas.pedidos.lock().unwrap().clone()
}

fn mandados(e: &Escritura<Falso, Base>) -> Vec<(String, Vec<(String, String)>)> {
    e.paginas.mandados.lock().unwrap().clone()
}

fn respuesta(comision_id: &str, mensaje_id: &str) -> PedidoDeRespuesta {
    PedidoDeRespuesta { comision_id: comision_id.into(), mensaje_id: mensaje_id.into(), texto: "Gracias, Ana.".into() }
}

fn mensaje(comision_id: &str, tipo: &str, id: &str) -> PedidoDeMensaje {
    PedidoDeMensaje {
        comision_id: comision_id.into(),
        destinatario: Destinatario { tipo: tipo.into(), id: id.into() },
        asunto: "Consulta".into(),
        texto: "Hola.".into(),
    }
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
async fn con_la_sesion_vencida_vuelve_a_entrar_una_sola_vez_antes_de_mandar() {
    let e = escritura(Falso { vencida: Mutex::new(true), retoma: true, ..Falso::default() });

    e.redactar(mensaje("1001", "tutor", "501")).await.unwrap();

    assert_eq!(pedidos(&e), ["redactar", "retomar", "redactar", "enviar"]);
}

#[tokio::test]
async fn si_no_puede_volver_a_entrar_no_manda_nada() {
    let e = escritura(Falso { vencida: Mutex::new(true), ..Falso::default() });

    assert!(e.redactar(mensaje("1001", "tutor", "501")).await.is_err());
    assert!(e.responder(respuesta("1001", "70002")).await.is_err());

    assert!(mandados(&e).is_empty());
}

#[tokio::test]
async fn el_mensaje_nuevo_va_a_un_docente_de_redactar_con_su_asunto_y_texto() {
    let e = escritura(Falso::default());

    e.redactar(mensaje("1001", "tutor", "502")).await.unwrap();
    e.redactar(mensaje("1001", "tutores", "0")).await.unwrap();

    let mandados = mandados(&e);
    assert_eq!(mandados.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(), ["enviar 1001", "enviar 1001"]);
    assert_eq!((campo(&mandados[0].1, "tutor[]"), campo(&mandados[0].1, "asunto")), ("502", "Consulta"));
    assert_eq!(campo(&mandados[1].1, "tutores[]"), "0");
}

#[tokio::test]
async fn no_manda_a_quien_no_figura_como_docente_en_redactar_ni_fuera_de_una_comision_que_se_sigue() {
    let e = escritura(Falso::default());

    let no_docente = "El destinatario no es docente de la materia";
    assert_eq!(e.redactar(mensaje("1001", "tutor", "503")).await, Err(no_docente.into()));
    assert_eq!(e.redactar(mensaje("1001", "alumno", "9001")).await, Err(no_docente.into()));
    assert!(e.redactar(mensaje("1002", "tutor", "501")).await.is_err());

    assert!(mandados(&e).is_empty());
}

#[tokio::test]
async fn la_respuesta_vuelve_a_abrir_el_mensaje_y_va_a_quien_lo_escribio() {
    let e = escritura(Falso::default());

    e.responder(respuesta("1001", "70002")).await.unwrap();

    assert_eq!(pedidos(&e), ["mensaje", "responder"]);
    let mandados = mandados(&e);
    assert_eq!(mandados[0].0, "responder 1001");
    assert_eq!((campo(&mandados[0].1, "respondeA"), campo(&mandados[0].1, "tutor[]")), ("70002", "501"));
}

#[tokio::test]
async fn no_responde_un_mensaje_que_no_esta_guardado_ni_fuera_de_una_comision_que_se_sigue() {
    let e = escritura(Falso::default());

    assert_eq!(e.responder(respuesta("1001", "70003")).await, Err("Ese mensaje no está en la bandeja de entrada de la materia".into()));
    assert!(e.responder(respuesta("1002", "70002")).await.is_err());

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
        assert_eq!(e.responder(respuesta("1001", "70002")).await, Err(error.into()));
        assert!(mandados(&e).is_empty(), "{error}");
    }
}
