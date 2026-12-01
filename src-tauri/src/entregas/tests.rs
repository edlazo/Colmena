//! Los casos de `tests/entregas-service.test.ts`. Los del archivo en disco (una ruta relativa, uno que ya no está,
//! una carpeta, uno que cambió desde que se eligió) no tienen par: en Tauri el archivo llega entero desde la ventana.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone};
use tokio::sync::Notify;

use super::*;
use crate::paginas::{ErrorDePagina, OpcionDeEntrega};
use crate::sesion::ErrorDeMiel;

fn opcion(id: &str, nombre: &str) -> OpcionDeEntrega {
    OpcionDeEntrega { id: id.into(), nombre: nombre.into() }
}

fn individual() -> FormularioDeEntrega {
    FormularioDeEntrega { cod_practica: "90001".into(), docentes: vec![opcion("0", "Todos")], grupal: false, grupos: vec![] }
}

fn grupal() -> FormularioDeEntrega {
    FormularioDeEntrega {
        cod_practica: "90001".into(),
        docentes: vec![opcion("0", "Todos"), opcion("5001", "DOCENTE, ANA")],
        grupal: true,
        grupos: vec![opcion("7003", "Grupo 03"), opcion("0", "Otro grupo")],
    }
}

fn paso(numero: i64, fecha: &str, archivo: &str) -> PasoHistorial {
    PasoHistorial::Entrega { numero: Some(numero), fecha: fecha.into(), archivo: Some(archivo.into()), grupo: None, mensaje: None }
}

fn anterior() -> PasoHistorial {
    paso(1, "2026-10-03T21:05:40", "v1.pdf")
}

fn nueva(archivo: &str) -> PasoHistorial {
    paso(2, "2026-10-17T10:05:12", archivo)
}

fn practica() -> Practica {
    Practica {
        id: "90001".into(),
        nombre: "Guía 2".into(),
        unidad: String::new(),
        tipo: "Obligatoria".into(),
        vencimiento: None,
        entrega: Some("2026-10-17T10:05:12".into()),
        correccion: None,
        estado: None,
        nota: None,
    }
}

fn vencida() -> ErrorDeLectura {
    ErrorDeLectura::Pagina(ErrorDePagina::SinSesion)
}

fn sin_conexion() -> ErrorDeLectura {
    ErrorDeLectura::Pedido(ErrorDePedido::Miel(ErrorDeMiel::Red))
}

/// MIeL de mentira: responde en orden lo que se le cargue y, si no hay nada cargado, el formulario individual con
/// una entrega anterior, una entrega que sale bien y, después, la entrega nueva arriba del historial.
#[derive(Default)]
struct Falsas {
    pedidos: Mutex<Vec<String>>,
    formularios: Mutex<VecDeque<Result<Option<FormularioDeEntrega>, ErrorDeLectura>>>,
    entregas: Mutex<VecDeque<Result<(), ErrorDePedido>>>,
    historiales: Mutex<VecDeque<Result<Vec<PasoHistorial>, ErrorDeLectura>>>,
    /// Si está, la entrega y la comprobación esperan a que se les avise.
    soltar_la_entrega: Option<Arc<Notify>>,
    soltar_la_comprobacion: Option<Arc<Notify>>,
    subidas: Mutex<Vec<Subida>>,
    puede_volver_a_entrar: bool,
    reingresos: AtomicUsize,
}

impl Falsas {
    fn pedidos(&self) -> Vec<String> {
        self.pedidos.lock().unwrap().clone()
    }

    fn entregas_que_salieron(&self) -> usize {
        self.pedidos().iter().filter(|p| p.starts_with("entregar")).count()
    }

    fn anotar(&self, pedido: String) {
        self.pedidos.lock().unwrap().push(pedido);
    }
}

impl PaginasDeEntrega for Falsas {
    async fn pagina_de_entrega(&self, comision_id: &str, practica_id: &str) -> Result<PaginaDeEntrega, ErrorDeLectura> {
        self.anotar(format!("formulario {comision_id}/{practica_id}"));
        let form = self.formularios.lock().unwrap().pop_front().unwrap_or_else(|| Ok(Some(individual())))?;
        Ok(PaginaDeEntrega { form, entregas: 1 })
    }

    async fn entregar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.anotar(format!("entregar {comision_id}"));
        self.subidas.lock().unwrap().push(subida);
        if let Some(soltar) = &self.soltar_la_entrega {
            soltar.notified().await;
        }
        self.entregas.lock().unwrap().pop_front().unwrap_or(Ok(()))
    }

    async fn practica(&self, comision_id: &str, practica_id: &str) -> Result<Vec<PasoHistorial>, ErrorDeLectura> {
        self.anotar(format!("practica {comision_id}/{practica_id}"));
        if let Some(soltar) = &self.soltar_la_comprobacion {
            soltar.notified().await;
        }
        self.historiales.lock().unwrap().pop_front().unwrap_or_else(|| Ok(vec![nueva("tp.pdf"), anterior()]))
    }

    async fn practicas(&self, comision_id: &str) -> Result<Vec<Practica>, ErrorDeLectura> {
        self.anotar(format!("practicas {comision_id}"));
        Ok(vec![practica()])
    }

    async fn retomar_la_sesion(&self) -> bool {
        self.reingresos.fetch_add(1, Ordering::SeqCst);
        self.puede_volver_a_entrar
    }
}

#[derive(Default)]
struct Alrededor {
    simulacion: AtomicBool,
    no_se_puede_anotar: bool,
    /// Las entregas anotadas para seguir buscándolas, sin las que se borraron después.
    sin_confirmar: Mutex<Vec<EntregaSinConfirmar>>,
    guardado: Mutex<Vec<String>>,
    registradas: Mutex<Vec<EntregaHecha>>,
}

impl AlrededorDeLaEntrega for Alrededor {
    fn simulacion(&self) -> bool {
        self.simulacion.load(Ordering::SeqCst)
    }

    fn anotar(&self, entrega: &EntregaSinConfirmar) -> Result<(), String> {
        if self.no_se_puede_anotar {
            return Err("base cerrada".into());
        }
        self.sin_confirmar.lock().unwrap().push(entrega.clone());
        Ok(())
    }

    fn olvidar(&self, entrega: &EntregaSinConfirmar) {
        self.sin_confirmar.lock().unwrap().retain(|e| e != entrega);
    }

    fn guardar(&self, comision_id: &str, practica_id: &str, practicas: &[Practica], historial: &[PasoHistorial]) -> Result<(), String> {
        let mut guardado = self.guardado.lock().unwrap();
        guardado.push(format!("practicas {comision_id} {}", practicas.len()));
        guardado.push(format!("practica {comision_id}/{practica_id} {}", historial.len()));
        Ok(())
    }

    fn registrada(&self, entrega: &EntregaHecha) {
        self.registradas.lock().unwrap().push(entrega.clone());
    }
}

fn a_las(hora: u32, minuto: u32, segundo: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, 17, hora, minuto, segundo).unwrap()
}

fn con(paginas: Falsas, alrededor: Alrededor) -> Entregas<Falsas, Alrededor> {
    Entregas::new(paginas, alrededor, Arc::new(|| a_las(10, 5, 0)))
}

fn entregas(paginas: Falsas) -> Entregas<Falsas, Alrededor> {
    con(paginas, Alrededor::default())
}

fn pedido() -> PedidoDeEntrega {
    PedidoDeEntrega { comision_id: "1001".into(), practica_id: "90001".into(), docente: "0".into(), grupo: None, mensaje: String::new() }
}

fn pedido_grupal() -> PedidoDeEntrega {
    PedidoDeEntrega { docente: "5001".into(), grupo: Some("7003".into()), mensaje: "Va la corrección.".into(), ..pedido() }
}

fn archivo(nombre: &str, bytes: usize) -> ArchivoElegido {
    ArchivoElegido { nombre: nombre.into(), datos: vec![b'x'; bytes] }
}

fn tp() -> ArchivoElegido {
    ArchivoElegido { nombre: "tp.pdf".into(), datos: vec![37, 80, 68, 70] }
}

fn real(token: &str) -> EnvioDeEntrega {
    EnvioDeEntrega { token: token.into(), simulada: false }
}

fn comprobante() -> ComprobanteDeEntrega {
    ComprobanteDeEntrega { fecha: "2026-10-17T10:05".into(), archivo: "tp.pdf".into(), bytes: 4, simulada: false }
}

fn sin_confirmar(resultado: Resultado<ResultadoDeEntrega>) -> String {
    match resultado {
        Ok(ResultadoDeEntrega::SinConfirmar { detalle, .. }) => detalle,
        otro => panic!("se esperaba una sin confirmar: {otro:?}"),
    }
}

async fn hasta_que(condicion: impl Fn() -> bool) {
    for _ in 0..200 {
        if condicion() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("no pasó a tiempo");
}

#[tokio::test]
async fn lee_el_formulario_de_la_practica_pedida() {
    let e = entregas(Falsas::default());
    assert_eq!(e.formulario("1001", "90001").await, Ok(Some(individual())));
    assert_eq!(e.paginas.pedidos(), ["formulario 1001/90001"]);
}

#[tokio::test]
async fn con_la_sesion_vencida_vuelve_a_entrar_y_lo_pide_una_vez_mas() {
    let e = entregas(Falsas { formularios: Mutex::new(vec![Err(vencida())].into()), puede_volver_a_entrar: true, ..Falsas::default() });

    assert_eq!(e.formulario("1001", "90001").await, Ok(Some(individual())));
    assert_eq!(e.paginas.reingresos.load(Ordering::SeqCst), 1);
    assert_eq!(e.paginas.pedidos().len(), 2);
}

#[tokio::test]
async fn si_no_puede_volver_a_entrar_o_el_error_es_otro_no_reintenta() {
    let e = entregas(Falsas { formularios: Mutex::new(vec![Err(vencida())].into()), ..Falsas::default() });
    assert_eq!(e.formulario("1001", "90001").await, Err("La sesión de MIeL venció".into()));
    assert_eq!(e.paginas.pedidos().len(), 1);

    let e = entregas(Falsas { formularios: Mutex::new(vec![Err(sin_conexion())].into()), puede_volver_a_entrar: true, ..Falsas::default() });
    assert_eq!(e.formulario("1001", "90001").await, Err("No se pudo conectar con MIeL".into()));
    assert_eq!((e.paginas.pedidos().len(), e.paginas.reingresos.load(Ordering::SeqCst)), (1, 0));
}

/// Unas entregas que ya leyeron `form`.
async fn listas(form: FormularioDeEntrega) -> Entregas<Falsas, Alrededor> {
    let e = entregas(Falsas { formularios: Mutex::new(vec![Ok(Some(form))].into()), ..Falsas::default() });
    e.formulario("1001", "90001").await.unwrap();
    e
}

#[tokio::test]
async fn arma_los_campos_del_formulario_de_miel_con_el_numero_de_practica_del_formulario() {
    let envio = listas(grupal()).await.preparar(&pedido_grupal(), &archivo("caja.pdf", 2_516_582)).unwrap();

    let campos: Vec<(&str, &str)> = envio.campos.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    assert_eq!(
        campos,
        [("codPractica", "90001"), ("tutorDestinatario", "5001"), ("observaciones", "Va la corrección."), ("grupal", "on"), ("grupo", "7003")]
    );
    assert_eq!((envio.nombre.as_str(), envio.bytes), ("caja.pdf", 2_516_582));
}

#[tokio::test]
async fn una_individual_no_manda_grupo() {
    let pedido = PedidoDeEntrega { docente: "0".into(), grupo: None, ..pedido_grupal() };
    let envio = listas(individual()).await.preparar(&pedido, &archivo("caja.pdf", 10)).unwrap();
    let nombres: Vec<&str> = envio.campos.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(nombres, ["codPractica", "tutorDestinatario", "observaciones"]);
}

#[tokio::test]
async fn la_simulacion_devuelve_el_comprobante_sin_pedirle_nada_mas_a_miel() {
    let e = listas(grupal()).await;
    let comprobante = ComprobanteDeEntrega { fecha: "2026-10-17T10:05".into(), archivo: "caja.pdf".into(), bytes: 10, simulada: true };
    assert_eq!(e.simular(&pedido_grupal(), &archivo("caja.pdf", 10)), Ok(comprobante));
    assert_eq!(e.paginas.pedidos().len(), 1);
}

#[tokio::test]
async fn rechaza_lo_que_no_se_puede_mandar() {
    let sin_leer = entregas(Falsas::default());
    assert!(sin_leer.preparar(&pedido_grupal(), &archivo("caja.pdf", 10)).unwrap_err().contains("Primero hay que leer"));

    let g = listas(grupal()).await;
    let i = listas(individual()).await;
    let casos: [(&Entregas<Falsas, Alrededor>, PedidoDeEntrega, ArchivoElegido, &str); 7] = [
        (&g, PedidoDeEntrega { docente: "9999".into(), ..pedido_grupal() }, archivo("caja.pdf", 10), "docente"),
        (&g, PedidoDeEntrega { grupo: Some("0".into()), ..pedido_grupal() }, archivo("caja.pdf", 10), "grupo"),
        (&g, PedidoDeEntrega { grupo: None, ..pedido_grupal() }, archivo("caja.pdf", 10), "grupo"),
        (&i, PedidoDeEntrega { docente: "0".into(), ..pedido_grupal() }, archivo("caja.pdf", 10), "grupo"),
        (&g, PedidoDeEntrega { mensaje: "x".repeat(2001), ..pedido_grupal() }, archivo("caja.pdf", 10), "2000 caracteres"),
        (&g, pedido_grupal(), archivo("caja.pdf", 0), "vacío"),
        (&g, pedido_grupal(), archivo("caja.pdf", MAX_BYTES + 1), "40 MB"),
    ];
    for (e, pedido, archivo, mensaje) in casos {
        let error = e.preparar(&pedido, &archivo).unwrap_err();
        assert!(error.contains(mensaje), "{error}");
    }
    // El mensaje se cuenta como en JavaScript: 2000 letras entran aunque tengan tilde.
    assert!(g.preparar(&PedidoDeEntrega { mensaje: "é".repeat(2000), ..pedido_grupal() }, &archivo("caja.pdf", 10)).is_ok());
    assert!(g.preparar(&pedido_grupal(), &archivo("caja.pdf", MAX_BYTES)).is_ok());
}

#[tokio::test]
async fn si_miel_deja_de_mostrar_el_formulario_lo_leido_antes_ya_no_sirve() {
    let e = entregas(Falsas { formularios: Mutex::new(vec![Ok(Some(grupal())), Ok(None)].into()), ..Falsas::default() });
    e.formulario("1001", "90001").await.unwrap();
    e.formulario("1001", "90001").await.unwrap();
    assert!(e.preparar(&pedido_grupal(), &archivo("caja.pdf", 10)).unwrap_err().contains("Primero hay que leer"));
}

/// Unas entregas que ya leyeron el formulario individual.
async fn leidas(paginas: Falsas, alrededor: Alrededor) -> Entregas<Falsas, Alrededor> {
    let e = con(paginas, alrededor);
    e.formulario("1001", "90001").await.unwrap();
    e
}

#[tokio::test]
async fn relee_el_formulario_manda_el_archivo_una_vez_y_comprueba_en_miel_que_figure() {
    let e = leidas(Falsas::default(), Alrededor::default()).await;

    let resultado = e.enviar(pedido(), tp(), real("a")).await;

    let en_miel = EntregaEnMiel { fecha: "2026-10-17T10:05:12".into(), numero: Some(2) };
    assert_eq!(resultado, Ok(ResultadoDeEntrega::Registrada { comprobante: comprobante(), en_miel }));
    assert_eq!(
        e.paginas.pedidos(),
        ["formulario 1001/90001", "formulario 1001/90001", "entregar 1001", "practica 1001/90001", "practicas 1001"]
    );
    // La lista primero, como en una vuelta: el historial se guarda sobre una práctica que ya existe.
    assert_eq!(*e.alrededor.guardado.lock().unwrap(), ["practicas 1001 1", "practica 1001/90001 2"]);
    let hecha = EntregaHecha { comision_id: "1001".into(), practica_id: "90001".into(), fecha: "2026-10-17T10:05:12".into(), numero: Some(2) };
    assert_eq!(*e.alrededor.registradas.lock().unwrap(), [hecha]);
    let subida = e.paginas.subidas.lock().unwrap()[0].clone();
    let campos: Vec<(&str, &str)> = subida.campos.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    assert_eq!(campos, [("codPractica", "90001"), ("tutorDestinatario", "0"), ("observaciones", "")]);
    assert_eq!((subida.archivo.campo.as_str(), subida.archivo.nombre.as_str(), subida.archivo.datos), ("archivo", "tp.pdf", vec![37, 80, 68, 70]));
}

#[tokio::test]
async fn la_misma_confirmacion_pedida_dos_veces_sale_una_sola_vez_y_da_el_mismo_resultado() {
    let e = leidas(Falsas::default(), Alrededor::default()).await;

    let (primera, segunda) = tokio::join!(e.enviar(pedido(), tp(), real("x")), e.enviar(pedido(), tp(), real("x")));

    assert!(primera.is_ok());
    assert_eq!(segunda, primera);
    assert_eq!(e.paginas.entregas_que_salieron(), 1);
    assert_eq!(e.enviar(pedido(), tp(), real("x")).await, primera);
    assert_eq!(e.paginas.entregas_que_salieron(), 1);
}

#[tokio::test]
async fn hay_una_entrega_en_curso_durante_la_cuenta_para_deshacer_y_mientras_sale() {
    let reloj = Arc::new(Mutex::new(a_las(10, 5, 0)));
    let hora = reloj.clone();
    let e = Entregas::new(Falsas::default(), Alrededor::default(), Arc::new(move || *hora.lock().unwrap()));
    assert!(!e.en_curso());

    e.cuenta(true);
    assert!(e.en_curso());
    e.cuenta(false);
    assert!(!e.en_curso());

    // Si la ventana se cae en plena cuenta y no avisa que terminó, al rato deja de contar.
    e.cuenta(true);
    *reloj.lock().unwrap() = a_las(10, 5, 29);
    assert!(e.en_curso());
    *reloj.lock().unwrap() = a_las(10, 5, 31);
    assert!(!e.en_curso());

    let soltar = Arc::new(Notify::new());
    let e = leidas(Falsas { soltar_la_entrega: Some(soltar.clone()), ..Falsas::default() }, Alrededor::default()).await;
    let mirar = async {
        hasta_que(|| e.paginas.entregas_que_salieron() == 1).await;
        assert!(e.en_curso() && e.ocupada());
        soltar.notify_one();
    };
    let (resultado, ()) = tokio::join!(e.enviar(pedido(), tp(), real("a")), mirar);
    assert!(resultado.is_ok());
    assert!(!e.en_curso() && !e.ocupada());
}

#[tokio::test]
async fn mientras_sale_una_entrega_no_deja_salir_otra() {
    let soltar = Arc::new(Notify::new());
    let e = leidas(Falsas { soltar_la_entrega: Some(soltar.clone()), ..Falsas::default() }, Alrededor::default()).await;
    let otra = async {
        hasta_que(|| e.paginas.entregas_que_salieron() == 1).await;
        let otra = e.enviar(pedido(), tp(), real("b")).await;
        soltar.notify_one();
        otra
    };

    let (primera, otra) = tokio::join!(e.enviar(pedido(), tp(), real("a")), otra);

    assert!(primera.is_ok());
    assert_eq!(otra, Err("Ya hay una entrega saliendo: esperá a que termine.".into()));
    assert_eq!(e.paginas.entregas_que_salieron(), 1);
}

#[tokio::test]
async fn si_falla_despues_de_salir_y_miel_sigue_sin_responder_no_reintenta_y_avisa_que_no_se_sabe_si_llego() {
    let paginas = Falsas {
        entregas: Mutex::new(vec![Err(ErrorDePedido::Miel(ErrorDeMiel::SubidaSinRespuesta))].into()),
        historiales: Mutex::new(vec![Err(sin_conexion())].into()),
        ..Falsas::default()
    };
    let e = leidas(paginas, Alrededor::default()).await;

    assert_eq!(sin_confirmar(e.enviar(pedido(), tp(), real("a")).await), "MIeL no respondió en 60 segundos");
    assert_eq!(e.paginas.entregas_que_salieron(), 1);
}

#[tokio::test]
async fn si_fallo_la_respuesta_pero_la_entrega_figura_en_miel_quedo_registrada() {
    let paginas = Falsas { entregas: Mutex::new(vec![Err(ErrorDePedido::Miel(ErrorDeMiel::SubidaSinRespuesta))].into()), ..Falsas::default() };
    let e = leidas(paginas, Alrededor::default()).await;

    assert!(matches!(e.enviar(pedido(), tp(), real("a")).await, Ok(ResultadoDeEntrega::Registrada { en_miel: EntregaEnMiel { numero: Some(2), .. }, .. })));
    assert_eq!(e.alrededor.registradas.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn la_da_por_registrada_aunque_miel_muestre_el_nombre_con_otras_mayusculas() {
    let e = leidas(Falsas { historiales: Mutex::new(vec![Ok(vec![nueva("TP.PDF"), anterior()])].into()), ..Falsas::default() }, Alrededor::default()).await;

    assert!(matches!(e.enviar(pedido(), tp(), real("a")).await, Ok(ResultadoDeEntrega::Registrada { .. })));
    assert_eq!(e.alrededor.registradas.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn si_la_entrega_de_mas_es_de_otro_archivo_no_la_da_por_registrada() {
    let historial = vec![nueva("de-un-companero.pdf"), anterior()];
    let e = leidas(Falsas { historiales: Mutex::new(vec![Ok(historial)].into()), ..Falsas::default() }, Alrededor::default()).await;

    let detalle = sin_confirmar(e.enviar(pedido(), tp(), real("a")).await);
    assert!(detalle.contains("otro archivo (de-un-companero.pdf)"), "{detalle}");
    assert!(e.alrededor.registradas.lock().unwrap().is_empty());
}

#[tokio::test]
async fn al_cerrar_la_app_espera_solo_la_subida_y_despues_no_deja_salir_otra() {
    let (soltar_la_entrega, soltar_la_comprobacion) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let paginas = Falsas {
        soltar_la_entrega: Some(soltar_la_entrega.clone()),
        soltar_la_comprobacion: Some(soltar_la_comprobacion.clone()),
        ..Falsas::default()
    };
    let e = leidas(paginas, Alrededor::default()).await;
    let cerrar = async {
        hasta_que(|| e.paginas.entregas_que_salieron() == 1).await;
        let cerrada = AtomicBool::new(false);
        let esperar = async {
            e.al_cerrar().await;
            cerrada.store(true, Ordering::SeqCst);
        };
        let soltar = async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            assert!(!cerrada.load(Ordering::SeqCst));
            soltar_la_entrega.notify_one();
        };
        tokio::join!(esperar, soltar);
        // La comprobación sigue, pero ya no hace falta esperarla para cerrar.
        hasta_que(|| e.paginas.pedidos().last().map(String::as_str) == Some("practica 1001/90001")).await;
        soltar_la_comprobacion.notify_one();
    };

    let (resultado, ()) = tokio::join!(e.enviar(pedido(), tp(), real("a")), cerrar);

    assert!(resultado.is_ok());
    assert_eq!(e.enviar(pedido(), tp(), real("b")).await, Err("Colmena se está cerrando: no se envió nada.".into()));
    assert!(e.alrededor.sin_confirmar.lock().unwrap().is_empty());
}

#[tokio::test]
async fn si_miel_respondio_pero_la_entrega_no_figura_no_la_da_por_registrada() {
    let e = leidas(Falsas { historiales: Mutex::new(vec![Ok(vec![anterior()])].into()), ..Falsas::default() }, Alrededor::default()).await;

    assert!(sin_confirmar(e.enviar(pedido(), tp(), real("a")).await).contains("todavía no figura"));
    assert!(!e.paginas.pedidos().contains(&"practicas 1001".to_string()));
    assert!(e.alrededor.guardado.lock().unwrap().is_empty());
    assert!(e.alrededor.registradas.lock().unwrap().is_empty());
}

#[tokio::test]
async fn una_sin_confirmar_queda_anotada_para_seguir_buscandola_y_una_registrada_no() {
    let muda = Falsas {
        entregas: Mutex::new(vec![Err(ErrorDePedido::Miel(ErrorDeMiel::SubidaSinRespuesta))].into()),
        historiales: Mutex::new(vec![Ok(vec![anterior()])].into()),
        ..Falsas::default()
    };
    let e = leidas(muda, Alrededor::default()).await;
    e.enviar(pedido(), tp(), real("a")).await.unwrap();
    let anotada = EntregaSinConfirmar {
        comision_id: "1001".into(),
        practica_id: "90001".into(),
        archivo: "tp.pdf".into(),
        entregas_antes: 1,
        enviada_el: iso(a_las(10, 5, 0).fixed_offset()),
    };
    assert_eq!(*e.alrededor.sin_confirmar.lock().unwrap(), [anotada]);

    let e = leidas(Falsas::default(), Alrededor::default()).await;
    e.enviar(pedido(), tp(), real("a")).await.unwrap();
    assert!(e.alrededor.sin_confirmar.lock().unwrap().is_empty());
}

#[tokio::test]
async fn se_anota_antes_de_salir_y_se_borra_al_confirmarla() {
    let soltar = Arc::new(Notify::new());
    let e = leidas(Falsas { soltar_la_entrega: Some(soltar.clone()), ..Falsas::default() }, Alrededor::default()).await;
    let mirar = async {
        hasta_que(|| e.paginas.entregas_que_salieron() == 1).await;
        assert_eq!(e.alrededor.sin_confirmar.lock().unwrap().len(), 1);
        soltar.notify_one();
    };

    let (resultado, ()) = tokio::join!(e.enviar(pedido(), tp(), real("a")), mirar);

    assert!(matches!(resultado, Ok(ResultadoDeEntrega::Registrada { .. })));
    assert!(e.alrededor.sin_confirmar.lock().unwrap().is_empty());
}

#[tokio::test]
async fn si_no_se_puede_anotar_para_seguir_buscandola_no_la_manda() {
    let e = leidas(Falsas::default(), Alrededor { no_se_puede_anotar: true, ..Alrededor::default() }).await;

    assert_eq!(e.enviar(pedido(), tp(), real("a")).await, Err("base cerrada".into()));
    assert_eq!(e.paginas.entregas_que_salieron(), 0);
}

#[tokio::test]
async fn si_el_freno_no_la_deja_salir_no_se_mando_nada_y_no_queda_anotada() {
    let frenada = ErrorDePedido::Frenado("Freno de emergencia activado: MIeL caído".into());
    let e = leidas(Falsas { entregas: Mutex::new(vec![Err(frenada)].into()), ..Falsas::default() }, Alrededor::default()).await;

    assert_eq!(e.enviar(pedido(), tp(), real("a")).await, Err("Freno de emergencia activado: MIeL caído".into()));
    assert!(e.alrededor.sin_confirmar.lock().unwrap().is_empty());
    assert!(!e.paginas.pedidos().iter().any(|p| p.starts_with("practica")));
}

#[tokio::test]
async fn si_no_se_puede_comprobar_lo_dice_con_el_motivo() {
    let e = leidas(Falsas { historiales: Mutex::new(vec![Err(sin_conexion())].into()), ..Falsas::default() }, Alrededor::default()).await;

    assert_eq!(
        sin_confirmar(e.enviar(pedido(), tp(), real("a")).await),
        "MIeL recibió el archivo, pero no se pudo comprobar que figure: No se pudo conectar con MIeL"
    );
}

#[tokio::test]
async fn no_manda_nada_sin_haber_leido_el_formulario_si_miel_ya_no_lo_muestra_o_si_cambio_el_modo_simulacion() {
    let sin_leer = con(Falsas::default(), Alrededor::default());
    assert!(sin_leer.enviar(pedido(), tp(), real("a")).await.unwrap_err().contains("Primero hay que leer"));
    assert_eq!(sin_leer.paginas.entregas_que_salieron(), 0);

    let ya_no = leidas(Falsas { formularios: Mutex::new(vec![Ok(Some(individual())), Ok(None)].into()), ..Falsas::default() }, Alrededor::default()).await;
    assert!(ya_no.enviar(pedido(), tp(), real("a")).await.unwrap_err().contains("ya no muestra el formulario"));
    assert_eq!(ya_no.paginas.entregas_que_salieron(), 0);

    let simulacion = Alrededor { simulacion: AtomicBool::new(true), ..Alrededor::default() };
    let cambio = leidas(Falsas::default(), simulacion).await;
    assert!(cambio.enviar(pedido(), tp(), real("a")).await.unwrap_err().contains("modo simulación cambió"));
    assert_eq!(cambio.paginas.entregas_que_salieron(), 0);
}

#[tokio::test]
async fn en_modo_simulacion_hace_todo_menos_el_envio() {
    let e = leidas(Falsas::default(), Alrededor { simulacion: AtomicBool::new(true), ..Alrededor::default() }).await;

    let resultado = e.enviar(pedido(), tp(), EnvioDeEntrega { token: "a".into(), simulada: true }).await;

    let comprobante = ComprobanteDeEntrega { simulada: true, ..comprobante() };
    assert_eq!(resultado, Ok(ResultadoDeEntrega::Simulada { comprobante }));
    assert_eq!(e.paginas.pedidos(), ["formulario 1001/90001"]);
}

#[test]
fn el_resultado_le_llega_a_la_ventana_como_en_electron() {
    let registrada = ResultadoDeEntrega::Registrada { comprobante: comprobante(), en_miel: EntregaEnMiel { fecha: "2026-10-17T10:05:12".into(), numero: Some(2) } };
    assert_eq!(
        serde_json::to_value(registrada).unwrap(),
        serde_json::json!({
            "estado": "registrada",
            "comprobante": { "fecha": "2026-10-17T10:05", "archivo": "tp.pdf", "bytes": 4, "simulada": false },
            "enMiel": { "fecha": "2026-10-17T10:05:12", "numero": 2 }
        })
    );
    let sin_confirmar = ResultadoDeEntrega::SinConfirmar { comprobante: comprobante(), detalle: "x".into() };
    assert_eq!(serde_json::to_value(sin_confirmar).unwrap()["estado"], "sinConfirmar");
    let pedido: PedidoDeEntrega =
        serde_json::from_value(serde_json::json!({ "comisionId": "1001", "practicaId": "90001", "docente": "0", "grupo": null, "mensaje": "" })).unwrap();
    assert_eq!(pedido, self::pedido());
}

#[test]
fn reconoce_el_mismo_archivo_sin_contar_espacios_signos_tildes_ni_mayusculas() {
    let casos = [
        ("TP 1 – Pérez.pdf", "TP_1_-_Perez.pdf", true),
        ("Guía 2.PDF", "guia2.pdf", true),
        ("tp1.pdf", "tp2.pdf", false),
        ("tp.pdf", "tp.zip", false),
    ];
    for (en_miel, elegido, mismo) in casos {
        assert_eq!(mismo_archivo(en_miel, elegido), mismo, "{en_miel} y {elegido}");
    }
}
