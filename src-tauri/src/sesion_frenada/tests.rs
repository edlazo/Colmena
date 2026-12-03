//! Los casos de `tests/braked-session.test.ts`.

use std::collections::VecDeque;
use std::io;
use std::time::Duration;

use chrono::{Local, TimeZone};

use super::*;
use crate::freno::{AlmacenDelFreno, Clase, DatosDelFreno};
use crate::sesion::Metodo;

struct SinGuardar;

impl AlmacenDelFreno for SinGuardar {
    fn cargar(&self) -> Option<DatosDelFreno> {
        None
    }

    fn guardar(&self, _: &DatosDelFreno) -> io::Result<()> {
        Ok(())
    }
}

/// Una sesión de mentira: responde lo que se le cargue, o queda colgada si no hay nada cargado.
#[derive(Default)]
struct Falsa {
    enviados: Arc<Mutex<Vec<String>>>,
    respuestas: VecDeque<Result<Respuesta, ErrorDeMiel>>,
}

impl Canal for Falsa {
    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel> {
        self.enviados.lock().unwrap().push(pedido.ruta.clone());
        match self.respuestas.pop_front() {
            Some(respuesta) => respuesta,
            None => pending().await,
        }
    }

    fn hay_pagina_abierta(&self) -> bool {
        false
    }
}

fn freno() -> Arc<Mutex<Freno>> {
    let reloj = Box::new(|| Local.with_ymd_and_hms(2026, 10, 14, 10, 0, 0).unwrap());
    Arc::new(Mutex::new(Freno::abrir(Box::new(SinGuardar), reloj, Box::new(|_| {}))))
}

fn sesion(respuestas: Vec<Result<Respuesta, ErrorDeMiel>>) -> (SesionFrenada<Falsa>, Arc<Mutex<Vec<String>>>, Arc<Mutex<Freno>>) {
    let falsa = Falsa { respuestas: respuestas.into(), ..Falsa::default() };
    let enviados = falsa.enviados.clone();
    let freno = freno();
    (SesionFrenada::new(falsa, freno.clone()), enviados, freno)
}

fn navegar(ruta: &str) -> Pedido {
    Pedido { metodo: Metodo::Get, ruta: ruta.into(), formulario: None, ajax: None, bajada: false, subida: None }
}

fn pagina(estado: u16) -> Result<Respuesta, ErrorDeMiel> {
    Ok(Respuesta { estado, cuerpo: "<html></html>".into(), bytes: None })
}

/// Un registro en memoria; cada anotación queda como "MÉTODO página resultado estado".
#[derive(Clone, Default)]
struct EnMemoria(Arc<Mutex<Vec<Anotacion>>>);

impl Registro for EnMemoria {
    fn anotar(&mut self, anotacion: Anotacion) {
        self.0.lock().unwrap().push(anotacion);
    }
}

impl EnMemoria {
    fn resumen(&self) -> Vec<String> {
        let estado = |e: Option<u16>| e.map_or("-".to_string(), |e| e.to_string());
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|a| format!("{:?} {} {} {}", a.metodo, a.pagina, a.resultado.texto(), estado(a.estado)))
            .collect()
    }
}

/// La sesión de `sesion`, con un registro en memoria.
fn registrada(respuestas: Vec<Result<Respuesta, ErrorDeMiel>>) -> (SesionFrenada<Falsa>, EnMemoria, Arc<Mutex<Vec<String>>>, Arc<Mutex<Freno>>) {
    let (sesion, enviados, freno) = sesion(respuestas);
    let registro = EnMemoria::default();
    (sesion.con_registro(Box::new(registro.clone())), registro, enviados, freno)
}

const DETENER: &str = "Lo detuviste con \"Detener todo\".";
const FRENADO: &str = "Freno de emergencia activado: Lo detuviste con \"Detener todo\".";

/// Espera a que el pedido llegue a la sesión de adentro.
async fn hasta_que_salga(enviados: &Arc<Mutex<Vec<String>>>, cuantos: usize) {
    for _ in 0..200 {
        if enviados.lock().unwrap().len() == cuantos {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("el pedido no salió");
}

#[tokio::test]
async fn deja_pasar_el_pedido_y_una_bajada_trae_los_bytes_tal_cual() {
    let bytes = vec![0x25, 0x50, 0x44, 0x46, 0xff, 0x00];
    let (mut sesion, enviados, freno) = sesion(vec![Ok(Respuesta { estado: 200, cuerpo: String::new(), bytes: Some(bytes.clone()) })]);
    let pedido = Pedido { bajada: true, ..navegar("/contenido/event/descargarElemento/comision/1/a/x.pdf/id/2") };

    let respuesta = sesion.pedir(&pedido, Clase::Vuelta, None).await.unwrap();

    assert_eq!(respuesta.bytes, Some(bytes));
    assert_eq!(enviados.lock().unwrap().len(), 1);
    assert_eq!(freno.lock().unwrap().pedidos_de_hoy(), 1);
}

#[tokio::test]
async fn con_el_freno_activado_no_manda_nada() {
    let (mut sesion, enviados, freno) = sesion(vec![pagina(200)]);
    freno.lock().unwrap().frenar(DETENER.into(), None);

    let resultado = sesion.pedir(&navegar("/principal/interno/"), Clase::Vuelta, None).await;

    assert_eq!(resultado, Err(ErrorDePedido::Frenado(FRENADO.into())));
    assert!(enviados.lock().unwrap().is_empty());
}

#[tokio::test]
async fn si_el_freno_salta_con_un_pedido_en_camino_lo_corta() {
    let (mut sesion, enviados, freno) = sesion(vec![]);
    let en_camino = tokio::spawn(async move { sesion.pedir(&navegar("/principal/interno/"), Clase::Vuelta, None).await });
    hasta_que_salga(&enviados, 1).await;

    freno.lock().unwrap().frenar(DETENER.into(), None);

    assert_eq!(en_camino.await.unwrap(), Err(ErrorDePedido::Frenado(FRENADO.into())));
}

/// Una sesión de mentira que responde 200 recién cuando se le avisa.
struct Demorada {
    enviados: Arc<Mutex<Vec<String>>>,
    responder: Arc<tokio::sync::Notify>,
}

impl Canal for Demorada {
    async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel> {
        self.enviados.lock().unwrap().push(pedido.ruta.clone());
        self.responder.notified().await;
        Ok(Respuesta { estado: 200, cuerpo: "<html></html>".into(), bytes: None })
    }

    fn hay_pagina_abierta(&self) -> bool {
        false
    }
}

fn entrega() -> Pedido {
    let archivo = crate::subida::ArchivoSubido { campo: "archivo".into(), nombre: "tp.pdf".into(), datos: vec![1] };
    let subida = crate::subida::armar(vec![("codPractica".into(), "90001".into())], archivo, &mut crate::vuelta::azar());
    Pedido { metodo: Metodo::Post, subida: Some(subida), ..navegar("/portafolio/event/nuevaEntrega/comision/1001") }
}

#[tokio::test]
async fn una_entrega_en_camino_no_se_corta_porque_un_archivo_a_medio_subir_no_se_sabe_como_queda() {
    let (enviados, responder) = (Arc::default(), Arc::new(tokio::sync::Notify::new()));
    let canal = Demorada { enviados: Arc::clone(&enviados), responder: responder.clone() };
    let freno = freno();
    let mut sesion = SesionFrenada::new(canal, freno.clone());
    let en_camino = tokio::spawn(async move { sesion.pedir(&entrega(), Clase::Manual, None).await });
    hasta_que_salga(&enviados, 1).await;

    freno.lock().unwrap().frenar(DETENER.into(), None);
    responder.notify_one();

    assert_eq!(en_camino.await.unwrap().map(|r| r.estado), Ok(200));
}

#[tokio::test]
async fn con_el_freno_activado_una_entrega_no_sale() {
    let (mut sesion, enviados, freno) = sesion(vec![pagina(200)]);
    freno.lock().unwrap().frenar(DETENER.into(), None);

    let resultado = sesion.pedir(&entrega(), Clase::Manual, None).await;

    assert_eq!(resultado.map(|r| r.estado), Err(ErrorDePedido::Frenado(FRENADO.into())));
    assert!(enviados.lock().unwrap().is_empty());
}

#[tokio::test]
async fn un_pedido_cortado_por_quien_lo_pidio_no_cuenta_como_error() {
    let (mut sesion, enviados, freno) = sesion(vec![]);
    let cancelar = CancellationToken::new();
    let cancelar_en_camino = cancelar.clone();
    let en_camino = tokio::spawn(async move {
        let resultado = sesion.pedir(&navegar("/principal/interno/"), Clase::Vuelta, Some(&cancelar_en_camino)).await;
        (resultado, sesion)
    });
    hasta_que_salga(&enviados, 1).await;

    cancelar.cancel();
    let (resultado, mut sesion) = en_camino.await.unwrap();
    assert_eq!(resultado, Err(ErrorDePedido::Cancelado));
    // Ya cortados de antemano, ni siquiera salen.
    for _ in 0..3 {
        assert_eq!(sesion.pedir(&navegar("/x"), Clase::Vuelta, Some(&cancelar)).await, Err(ErrorDePedido::Cancelado));
    }

    assert_eq!(enviados.lock().unwrap().len(), 1);
    assert_eq!(freno.lock().unwrap().estado(), EstadoDelFreno::EnMarcha);
}

#[tokio::test]
async fn los_errores_de_conexion_cuentan_para_el_freno() {
    let (mut sesion, _, freno) = sesion(vec![Err(ErrorDeMiel::Red), Err(ErrorDeMiel::Red), Err(ErrorDeMiel::Red)]);

    for i in 0..3 {
        let resultado = sesion.pedir(&navegar(&format!("/p{i}")), Clase::Vuelta, None).await;
        assert_eq!(resultado, Err(ErrorDePedido::Miel(ErrorDeMiel::Red)));
    }

    assert!(matches!(freno.lock().unwrap().estado(), EstadoDelFreno::Esperando { .. }));
}

#[tokio::test]
async fn una_respuesta_503_frena_y_el_pedido_siguiente_ya_no_sale() {
    let (mut sesion, enviados, _) = sesion(vec![pagina(503), pagina(200)]);

    assert_eq!(sesion.pedir(&navegar("/principal/interno/"), Clase::Vuelta, None).await.unwrap().estado, 503);

    let resultado = sesion.pedir(&navegar("/calendario/calendario/"), Clase::Vuelta, None).await;
    assert!(matches!(resultado, Err(ErrorDePedido::Frenado(_))));
    assert_eq!(enviados.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn lo_que_pide_el_usuario_no_cuenta_para_la_vuelta() {
    let (mut sesion, _, freno) = sesion(vec![pagina(200), pagina(200)]);
    freno.lock().unwrap().empezar_vuelta();

    sesion.pedir(&navegar("/portafolio/practicas/comision/1001"), Clase::Manual, None).await.unwrap();
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), freno::POR_VUELTA);
    sesion.pedir(&navegar("/principal/interno/"), Clase::Vuelta, None).await.unwrap();
    assert_eq!(freno.lock().unwrap().lugar_en_la_vuelta(), freno::POR_VUELTA - 1);
}

#[test]
fn los_errores_se_explican_como_en_electron() {
    assert_eq!(ErrorDePedido::Miel(ErrorDeMiel::Red).mensaje(), "No se pudo conectar con MIeL");
    assert_eq!(ErrorDePedido::Frenado(FRENADO.into()).mensaje(), FRENADO);
}

#[tokio::test]
async fn anota_cada_pedido_sin_parametros_ni_formulario() {
    let fallas = [Err(ErrorDeMiel::Red), Err(ErrorDeMiel::SinRespuesta), Err(ErrorDeMiel::Cortada)];
    let (mut sesion, registro, _, _) = registrada([pagina(200), pagina(404)].into_iter().chain(fallas).collect());
    let ingreso = Pedido {
        metodo: Metodo::Post,
        formulario: Some(vec![("usuario".into(), "alumno".into()), ("clave".into(), "secreta".into())]),
        ..navegar("/principal/event/login/?_=1")
    };

    sesion.pedir(&ingreso, Clase::Vuelta, None).await.unwrap();
    sesion.pedir(&navegar("/no-existe"), Clase::Vuelta, None).await.unwrap();
    for ruta in ["/caido", "/lento", "/cortado"] {
        sesion.pedir(&navegar(ruta), Clase::Vuelta, None).await.unwrap_err();
    }

    assert_eq!(
        registro.resumen(),
        [
            "Post /principal/event/login/ ok 200",
            "Get /no-existe error 404",
            "Get /caido sin conexión -",
            "Get /lento sin respuesta -",
            "Get /cortado conexión cortada -"
        ]
    );
    let anotado = format!("{:?}", registro.0.lock().unwrap());
    assert!(!anotado.contains("secreta") && !anotado.contains("alumno"));
}

#[tokio::test]
async fn anota_lo_que_el_freno_no_deja_salir_y_lo_que_corta() {
    let (mut sesion, registro, enviados, freno) = registrada(vec![]);
    let en_camino = tokio::spawn(async move {
        let resultado = sesion.pedir(&navegar("/principal/interno/"), Clase::Vuelta, None).await;
        (resultado, sesion)
    });
    hasta_que_salga(&enviados, 1).await;

    freno.lock().unwrap().frenar(DETENER.into(), None);
    let (_, mut sesion) = en_camino.await.unwrap();
    sesion.pedir(&navegar("/calendario/calendario/"), Clase::Vuelta, None).await.unwrap_err();

    assert_eq!(registro.resumen(), ["Get /principal/interno/ cortada -", "Get /calendario/calendario/ frenada -"]);
}
