//! Los casos de `tests/brake.test.ts`, con un reloj que se mueve a mano.

use std::sync::{Arc, Mutex};

use super::*;
use crate::archivo_protegido::de_prueba;

#[derive(Default)]
struct Guardado {
    datos: Option<DatosDelFreno>,
    veces: u32,
    falla: bool,
}

/// Un almacén en memoria que se puede mirar desde el test.
#[derive(Clone, Default)]
struct EnMemoria(Arc<Mutex<Guardado>>);

impl AlmacenDelFreno for EnMemoria {
    fn cargar(&self) -> Option<DatosDelFreno> {
        self.0.lock().unwrap().datos.clone()
    }

    fn guardar(&self, datos: &DatosDelFreno) -> io::Result<()> {
        let mut guardado = self.0.lock().unwrap();
        if guardado.falla {
            return Err(io::Error::other("disco lleno"));
        }
        guardado.veces += 1;
        guardado.datos = Some(datos.clone());
        Ok(())
    }
}

impl EnMemoria {
    fn datos(&self) -> DatosDelFreno {
        self.0.lock().unwrap().datos.clone().unwrap()
    }

    fn veces(&self) -> u32 {
        self.0.lock().unwrap().veces
    }
}

fn hora(dia: u32, hora: u32, minuto: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, dia, hora, minuto, 0).unwrap()
}

/// Un freno con su almacén, su reloj y los estados que fue avisando.
struct Prueba {
    almacen: EnMemoria,
    ahora: Arc<Mutex<DateTime<Local>>>,
    avisos: Arc<Mutex<Vec<EstadoDelFreno>>>,
}

impl Prueba {
    fn new() -> Prueba {
        Prueba { almacen: EnMemoria::default(), ahora: Arc::new(Mutex::new(hora(14, 10, 0))), avisos: Arc::default() }
    }

    fn abrir(&self) -> Freno {
        let ahora = self.ahora.clone();
        let mut freno = Freno::abrir(Box::new(self.almacen.clone()), Box::new(move || *ahora.lock().unwrap()), Box::new(|_| {}));
        let avisos = self.avisos.clone();
        freno.al_cambiar(move |estado| avisos.lock().unwrap().push(estado.clone()));
        freno
    }

    fn ir_a(&self, momento: DateTime<Local>) {
        *self.ahora.lock().unwrap() = momento;
    }

    fn avanzar(&self, minutos: i64) {
        *self.ahora.lock().unwrap() += Duration::minutes(minutos);
    }

    fn avisos(&self) -> Vec<EstadoDelFreno> {
        self.avisos.lock().unwrap().clone()
    }
}

const DETENER: &str = "Lo detuviste con \"Detener todo\".";

/// Pide `n` páginas distintas.
fn pedir_varias(freno: &mut Freno, n: u32, prefijo: &str) {
    for i in 0..n {
        freno.admitir(&format!("{prefijo}{i}"), Clase::Vuelta).unwrap();
    }
}

fn ingresar(freno: &mut Freno) -> Result<(), ErrorDeFreno> {
    freno.admitir(RUTA_DE_INGRESO, Clase::Vuelta)
}

fn frenado_hasta(estado: EstadoDelFreno) -> Option<Option<String>> {
    match estado {
        EstadoDelFreno::Frenado { hasta, .. } => Some(hasta),
        _ => None,
    }
}

fn iso_local(momento: DateTime<Local>) -> String {
    iso(momento.fixed_offset())
}

#[test]
fn en_marcha_deja_salir_los_pedidos_y_cuenta_los_del_dia() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    pedir_varias(&mut freno, 3, "/pagina/");

    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);
    let datos = prueba.almacen.datos();
    assert_eq!((datos.dia.as_str(), datos.en_el_dia), ("2026-10-14", 3));
    assert_eq!(freno.pedidos_de_hoy(), 3);
}

#[test]
fn el_conteo_diario_vuelve_a_cero_al_dia_siguiente() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    pedir_varias(&mut freno, 5, "/pagina/");

    prueba.ir_a(hora(15, 7, 10));
    assert_eq!(freno.pedidos_de_hoy(), 0);
    freno.admitir("/principal/interno/", Clase::Vuelta).unwrap();

    let datos = prueba.almacen.datos();
    assert_eq!((datos.dia.as_str(), datos.en_el_dia), ("2026-10-15", 1));
}

#[test]
fn frenado_no_deja_salir_nada_y_sigue_asi_aunque_la_app_se_vuelva_a_abrir() {
    let prueba = Prueba::new();
    prueba.abrir().frenar(DETENER.into(), None);

    let mut otra_vez = prueba.abrir();

    assert_eq!(otra_vez.admitir("/", Clase::Vuelta), Err(ErrorDeFreno(format!("Freno de emergencia activado: {DETENER}"))));
    assert!(matches!(otra_vez.estado(), EstadoDelFreno::Frenado { motivo, hasta: None, .. } if motivo == DETENER));
}

#[test]
fn corta_los_pedidos_que_estaban_en_camino() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    let en_camino = freno.senal();

    freno.frenar(DETENER.into(), None);

    assert!(en_camino.is_cancelled());
    assert!(!freno.senal().is_cancelled());
}

#[test]
fn reanudar_vuelve_a_dejar_salir_pedidos_y_avisa_el_cambio() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.frenar(DETENER.into(), None);

    freno.reanudar();

    assert_eq!(freno.admitir("/", Clase::Vuelta), Ok(()));
    let avisos: Vec<bool> = prueba.avisos().iter().map(|e| *e == EstadoDelFreno::EnMarcha).collect();
    assert_eq!(avisos, [false, true]);
}

#[test]
fn mas_de_2_inicios_de_sesion_en_una_hora_frenan_antes_de_mandar_el_tercero() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    ingresar(&mut freno).unwrap();
    prueba.ir_a(hora(14, 10, 30));
    ingresar(&mut freno).unwrap();

    let error = ingresar(&mut freno).unwrap_err();
    assert_eq!(error.0, "Freno de emergencia activado: Hubo más de 2 inicios de sesión en una hora.");
    assert_eq!(frenado_hasta(freno.estado()), Some(None));
}

#[test]
fn despues_de_reanudar_se_puede_volver_a_iniciar_sesion() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    ingresar(&mut freno).unwrap();
    ingresar(&mut freno).unwrap();
    let _ = ingresar(&mut freno);

    freno.reanudar();

    assert_eq!(ingresar(&mut freno), Ok(()));
}

#[test]
fn los_inicios_de_sesion_de_hace_mas_de_una_hora_no_cuentan() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    ingresar(&mut freno).unwrap();
    ingresar(&mut freno).unwrap();

    prueba.ir_a(hora(14, 11, 1));

    assert_eq!(ingresar(&mut freno), Ok(()));
}

#[test]
fn la_misma_pagina_mas_de_3_veces_en_una_vuelta_frena_y_fuera_de_una_vuelta_no() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    for _ in 0..5 {
        freno.admitir("/principal/event/isLogged/?_=1", Clase::Vuelta).unwrap();
    }

    freno.empezar_vuelta();
    for i in 0..3 {
        freno.admitir(&format!("/principal/interno/?_={i}"), Clase::Vuelta).unwrap();
    }

    let error = freno.admitir("/principal/interno/", Clase::Vuelta).unwrap_err();
    assert!(error.0.contains("la misma página más de 3 veces"), "{}", error.0);
}

#[test]
fn lo_que_pide_el_usuario_durante_una_vuelta_no_cuenta_para_la_vuelta_si_para_el_dia() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.empezar_vuelta();
    let practica = "/portafolio/entregas/comision/1001/id/90001";
    for _ in 0..3 {
        freno.admitir(practica, Clase::Vuelta).unwrap();
    }
    for _ in 0..5 {
        freno.admitir(practica, Clase::Manual).unwrap();
    }
    pedir_varias(&mut freno, 37, "/pagina/");

    // La vuelta lleva 40 propios: el próximo suyo frena, aunque antes salieron 5 del usuario.
    let error = freno.admitir("/otra", Clase::Vuelta).unwrap_err();
    assert!(error.0.ends_with("Una vuelta pasó las 40 peticiones."));
    assert_eq!(prueba.almacen.datos().en_el_dia, 45);
}

#[test]
fn dice_cuantos_pedidos_le_quedan_a_la_vuelta_en_curso() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    assert_eq!(freno.lugar_en_la_vuelta(), POR_VUELTA);

    freno.empezar_vuelta();
    pedir_varias(&mut freno, 37, "/pagina/");
    freno.admitir("/otra", Clase::Manual).unwrap();
    assert_eq!(freno.lugar_en_la_vuelta(), 3);
}

#[test]
fn mas_de_40_pedidos_en_una_vuelta_frenan_hasta_el_dia_siguiente() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.empezar_vuelta();
    pedir_varias(&mut freno, 40, "/pagina/");

    assert!(freno.admitir("/otra", Clase::Vuelta).unwrap_err().0.ends_with("Una vuelta pasó las 40 peticiones."));
    assert_eq!(frenado_hasta(freno.estado()), Some(Some(iso_local(hora(15, 0, 0)))));
}

#[test]
fn mas_de_300_pedidos_en_un_dia_frenan_hasta_el_dia_siguiente_y_ahi_se_levanta_solo() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    for vuelta in 0..10 {
        freno.empezar_vuelta();
        pedir_varias(&mut freno, 30, &format!("/vuelta{vuelta}/"));
        freno.terminar_vuelta();
    }

    assert!(freno.admitir("/otra", Clase::Vuelta).unwrap_err().0.ends_with("Se llegó a 300 peticiones en el día."));

    prueba.avanzar(14 * 60);
    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);
    assert_eq!(prueba.avisos().last(), Some(&EstadoDelFreno::EnMarcha));
    assert_eq!(freno.admitir("/", Clase::Vuelta), Ok(()));
}

fn bajada(id: u32) -> String {
    format!("/contenido/event/descargarElemento/comision/1001/a/a.pdf/id/{id}")
}

#[test]
fn la_primera_bajada_lleva_su_propia_cuenta_y_no_suma_a_la_del_dia_ni_a_la_de_la_vuelta() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.empezar_vuelta();
    for i in 0..60 {
        freno.admitir(&bajada(i), Clase::PrimeraBajada).unwrap();
    }
    pedir_varias(&mut freno, 40, "/pagina/");
    freno.terminar_vuelta();

    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);
    let datos = prueba.almacen.datos();
    assert_eq!((datos.en_el_dia, datos.primeras_bajadas), (40, 60));
}

#[test]
fn mas_de_500_bajadas_en_un_dia_frenan_todo_hasta_el_dia_siguiente_y_ahi_vuelven_a_cero() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    for i in 0..500 {
        freno.admitir(&bajada(i), Clase::PrimeraBajada).unwrap();
    }

    let error = freno.admitir(&bajada(500), Clase::PrimeraBajada).unwrap_err();
    assert!(error.0.ends_with("Se llegó a 500 descargas de material en el día."));
    assert_eq!(frenado_hasta(freno.estado()), Some(Some(iso_local(hora(15, 0, 0)))));
    assert!(freno.admitir("/principal/interno/", Clase::Vuelta).is_err());

    prueba.avanzar(14 * 60);
    freno.admitir(&bajada(501), Clase::PrimeraBajada).unwrap();
    let datos = prueba.almacen.datos();
    assert_eq!((datos.dia.as_str(), datos.primeras_bajadas), ("2026-10-15", 1));
}

#[test]
fn con_el_freno_activado_la_primera_bajada_no_sale() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.frenar(DETENER.into(), None);

    assert!(freno.admitir(&bajada(1), Clase::PrimeraBajada).is_err());
}

#[test]
fn tres_errores_seguidos_hacen_esperar_5_minutos_el_cuarto_15_y_el_quinto_frena() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.registrar(Resultado::Fallo);
    freno.registrar(Resultado::Estado(500));
    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);

    freno.registrar(Resultado::Fallo);
    assert!(matches!(freno.estado(), EstadoDelFreno::Esperando { hasta, .. } if hasta == iso_local(hora(14, 10, 5))));
    let error = freno.admitir("/", Clase::Vuelta).unwrap_err();
    assert!(error.0.contains("se vuelve a intentar a las 10:05"), "{}", error.0);

    prueba.avanzar(5);
    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);
    freno.registrar(Resultado::Fallo);
    assert!(matches!(freno.estado(), EstadoDelFreno::Esperando { hasta, .. } if hasta == iso_local(hora(14, 10, 20))));

    prueba.avanzar(15);
    freno.registrar(Resultado::Estado(502));
    assert!(matches!(
        freno.estado(),
        EstadoDelFreno::Frenado { motivo, hasta: None, .. } if motivo == "5 errores seguidos al hablar con MIeL."
    ));
}

#[test]
fn dice_cuando_se_levanta_solo() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    assert_eq!(freno.vence_el(), None);

    for _ in 0..3 {
        freno.registrar(Resultado::Fallo);
    }
    assert_eq!(freno.vence_el(), Some(hora(14, 10, 5).fixed_offset()));

    prueba.avanzar(5);
    freno.estado();
    assert_eq!(freno.vence_el(), None);
    freno.frenar(DETENER.to_string(), None);
    assert_eq!(freno.vence_el(), None);
}

#[test]
fn una_respuesta_correcta_vuelve_a_cero_los_errores_seguidos() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.registrar(Resultado::Fallo);
    freno.registrar(Resultado::Fallo);
    freno.registrar(Resultado::Estado(200));

    freno.registrar(Resultado::Fallo);

    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);
}

#[test]
fn miel_respondiendo_429_o_503_frena_en_el_acto() {
    for (estado, esperado) in [(429, "MIeL respondió 429 (demasiadas peticiones)."), (503, "MIeL respondió 503 (servicio no disponible).")] {
        let prueba = Prueba::new();
        let mut freno = prueba.abrir();

        freno.registrar(Resultado::Estado(estado));

        assert!(matches!(freno.estado(), EstadoDelFreno::Frenado { motivo, hasta: None, .. } if motivo == esperado));
    }
}

#[test]
fn un_404_no_cuenta_como_error_de_miel() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();

    for _ in 0..5 {
        freno.registrar(Resultado::Estado(404));
    }

    assert_eq!(freno.estado(), EstadoDelFreno::EnMarcha);
}

#[test]
fn detener_todo_funciona_durante_la_espera_por_errores_y_ya_no_se_levanta_solo() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    for _ in 0..3 {
        freno.registrar(Resultado::Fallo);
    }
    assert!(matches!(freno.estado(), EstadoDelFreno::Esperando { .. }));

    freno.frenar(DETENER.into(), None);
    prueba.avanzar(60);

    assert_eq!(frenado_hasta(freno.estado()), Some(None));
}

#[test]
fn dentro_de_una_vuelta_guarda_los_conteos_una_sola_vez_al_terminarla() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    let antes = prueba.almacen.veces();

    freno.empezar_vuelta();
    pedir_varias(&mut freno, 10, "/pagina/");
    assert_eq!(prueba.almacen.veces(), antes);
    freno.terminar_vuelta();

    assert_eq!(prueba.almacen.veces(), antes + 1);
    assert_eq!(prueba.almacen.datos().en_el_dia, 10);
}

#[test]
fn un_inicio_de_sesion_dentro_de_una_vuelta_se_guarda_enseguida() {
    let prueba = Prueba::new();
    let mut freno = prueba.abrir();
    freno.empezar_vuelta();

    ingresar(&mut freno).unwrap();

    assert_eq!(prueba.almacen.datos().inicios.len(), 1);
}

#[test]
fn si_no_puede_guardar_su_estado_avisa() {
    let prueba = Prueba::new();
    let errores = Arc::new(Mutex::new(vec![]));
    let anotados = errores.clone();
    let mut freno = Freno::abrir(
        Box::new(prueba.almacen.clone()),
        Box::new(|| hora(14, 10, 0)),
        Box::new(move |err: io::Error| anotados.lock().unwrap().push(err.to_string())),
    );
    prueba.almacen.0.lock().unwrap().falla = true;

    freno.frenar(DETENER.into(), None);

    assert_eq!(*errores.lock().unwrap(), ["disco lleno"]);
    assert!(matches!(freno.estado(), EstadoDelFreno::Frenado { .. }));
}

#[test]
fn guarda_su_estado_protegido_con_los_nombres_de_electron() {
    let (archivo, ruta) = de_prueba("freno");
    let datos = DatosDelFreno {
        estado: EstadoDelFreno::Frenado { motivo: DETENER.into(), desde: "2026-10-14T13:00:00.000Z".into(), hasta: None },
        dia: "2026-10-14".into(),
        en_el_dia: 7,
        primeras_bajadas: 2,
        inicios: vec!["2026-10-14T12:30:00.000Z".into()],
        errores: 1,
    };
    archivo.guardar(&datos).unwrap();

    assert_eq!(archivo.cargar(), Some(datos.clone()));
    assert!(!String::from_utf8_lossy(&std::fs::read(&ruta).unwrap()).contains("Detener"));
    let json = serde_json::to_value(&datos).unwrap();
    assert_eq!(json["state"]["status"], "stopped");
    assert_eq!(json["state"]["until"], Value::Null);
    assert_eq!(json["dayCount"], 7);
}

#[test]
fn lo_guardado_que_no_se_entiende_es_como_no_tener_nada() {
    assert_eq!(DatosDelFreno::desde_json(b"no es json"), None);
    assert_eq!(DatosDelFreno::desde_json(br#"{"state":{"status":"running"}}"#), None);
    assert_eq!(DatosDelFreno::desde_json(br#"{"state":{"status":"otro"},"logins":[]}"#), None);
    // Los conteos ilegibles valen cero y los inicios que no son texto se descartan.
    let datos = DatosDelFreno::desde_json(br#"{"state":{"status":"running"},"logins":["a",3],"dayCount":"x"}"#).unwrap();
    assert_eq!((datos.en_el_dia, datos.inicios), (0, vec!["a".to_string()]));
}
