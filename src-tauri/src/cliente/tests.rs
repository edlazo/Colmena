//! Los casos de `tests/miel-client.test.ts` para entrar, y los de `tests/auth-service.test.ts` sobre la
//! portada y los pedidos que salen.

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
        Ok(Respuesta { estado, cuerpo: cuerpo.into(), bytes: None })
    }

    fn pagina_abierta(&self) -> Option<&str> {
        self.pagina.as_deref()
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
