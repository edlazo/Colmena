//! Los casos de `tests/round.test.ts`, con un MIeL de mentira como `FakePages` y la base propia. Quedan
//! afuera los que dependen de partes que todavía no están en Rust: las entregas sin confirmar, seguir y
//! dejar de seguir una materia, y las notificaciones.

use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::base::Base;
use crate::cifrado::clave_nueva;
use crate::cuenta::{DatosDeLaCuenta, DatosEnLaBase};
use crate::panel::iso;
use crate::paginas::{
    BandejaDeEntrada, CarpetaMaterial, Comision, ElementoMaterial, ErrorDePagina, Evento, MensajeCompleto, MensajeResumen,
    PasoHistorial, Practica, PublicacionForo, SeccionMaterial, TemaForo, TipoDeElemento,
};
use crate::sesion_frenada::ErrorDePedido;

fn comision(id: &str, codigo: &str, mensajes: i64, foro: i64) -> Comision {
    Comision {
        id: id.into(),
        nombre: format!("Materia {id}"),
        codigo: codigo.into(),
        comision: "01-1300".into(),
        rol: "Alumno/a".into(),
        sin_leer: SinLeer { mensajes, foro },
    }
}

fn mensaje(id: &str) -> MensajeResumen {
    MensajeResumen {
        id: id.into(),
        fecha: "2026-10-10".into(),
        remitente: "Docente, Ana".into(),
        asunto: "Aviso".into(),
        leido: false,
        adjunto: false,
        de_practica: false,
    }
}

fn tema(id: &str, mensajes: i64, ultimo_mensaje: &str) -> TemaForo {
    TemaForo {
        id: id.into(),
        titulo: format!("Tema {id}"),
        descripcion: "Consultas".into(),
        publico: true,
        abierto: true,
        mensajes,
        ultimo_mensaje: Some(ultimo_mensaje.into()),
        sin_leer: 0,
    }
}

fn practica(id: &str) -> Practica {
    Practica {
        id: id.into(),
        nombre: format!("TP {id}"),
        unidad: "Unidad 1".into(),
        tipo: "Obligatoria".into(),
        vencimiento: None,
        entrega: None,
        correccion: None,
        estado: None,
        nota: None,
    }
}

fn corregida(id: &str, correccion: &str) -> Practica {
    Practica { entrega: Some("2026-10-03T21:05:40".into()), correccion: Some(correccion.into()), ..practica(id) }
}

fn evento(nombre: &str, comision_id: Option<&str>) -> Evento {
    Evento {
        fecha: "2026-10-30".into(),
        comision_id: comision_id.map(str::to_string),
        curso: comision_id.map_or("Calendario personal".into(), |id| format!("Materia {id}")),
        nombre: nombre.into(),
        lugar: String::new(),
        horario: String::new(),
    }
}

fn elemento(id: &str) -> ElementoMaterial {
    ElementoMaterial {
        id: id.into(),
        tipo: TipoDeElemento::Archivo,
        nombre: format!("Archivo {id}"),
        descripcion: None,
        lectura: "Obligatoria".into(),
        subida: "2026-08-10".into(),
        bytes: Some(1024),
        url: format!("/contenido/event/descargarElemento/comision/1001/a/a{id}.pdf/id/{id}"),
        archivo: Some(format!("a{id}.pdf")),
    }
}

fn carpeta(nombre: &str, secciones: Vec<(&str, Vec<ElementoMaterial>)>) -> CarpetaMaterial {
    CarpetaMaterial {
        nombre: nombre.into(),
        descripcion: None,
        secciones: secciones
            .into_iter()
            .map(|(seccion, elementos)| SeccionMaterial { nombre: seccion.into(), descripcion: None, elementos })
            .collect(),
    }
}

fn docente(id: &str, rol: &str, texto: &str) -> PublicacionForo {
    PublicacionForo {
        id: id.into(),
        hilo_id: "90".into(),
        autor: if rol == "Tutor/a" { "Docente, Ana".into() } else { "ALUMNO, BRUNO".into() },
        rol: rol.into(),
        fecha: "2026-10-14T09:00:00".into(),
        texto: texto.into(),
    }
}

/// Un MIeL de mentira: devuelve lo que se le cargue y anota qué páginas se pidieron.
struct PaginasFalsas {
    abiertas: Vec<String>,
    comisiones: Vec<Comision>,
    nombre: Option<String>,
    bandejas: HashMap<String, Vec<MensajeResumen>>,
    temas: HashMap<String, Vec<TemaForo>>,
    practicas: HashMap<String, Vec<Practica>>,
    historiales: HashMap<String, Vec<PasoHistorial>>,
    eventos: Vec<Evento>,
    material: HashMap<String, Vec<CarpetaMaterial>>,
    textos: HashMap<String, String>,
    publicaciones: HashMap<String, Vec<PublicacionForo>>,
    /// Errores que devuelve la página principal, de a uno por pedido.
    errores_de_la_principal: Vec<ErrorDeLectura>,
    /// Página que no se puede leer.
    falla: Option<String>,
    /// Página en la que salta el freno de emergencia.
    frena: Option<String>,
    /// Página en la que se cierra la sesión mientras viene en camino: corta la vuelta y llega igual.
    corta: Option<(String, CancellationToken)>,
    /// Página que, al pedirse, cambia la base con este SQL: así se hace fallar lo que viene después.
    cambia_la_base: Option<(String, Arc<Mutex<Base>>, &'static str)>,
}

fn lista<T>(pares: Vec<(&str, Vec<T>)>) -> HashMap<String, Vec<T>> {
    pares.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

impl PaginasFalsas {
    fn new() -> PaginasFalsas {
        PaginasFalsas {
            abiertas: vec![],
            comisiones: vec![comision("1001", "2001", 0, 0), comision("1002", "2002", 0, 0), comision("9001", "TUTO_DEP", 1, 0)],
            nombre: Some("PRUEBA, ALUMNO".into()),
            bandejas: lista(vec![("1001", vec![mensaje("70001")]), ("1002", vec![])]),
            temas: lista(vec![("1001", vec![tema("80001", 3, "2026-10-10T10:00:00")]), ("1002", vec![])]),
            practicas: lista(vec![("1001", vec![practica("90001")]), ("1002", vec![practica("0")])]),
            historiales: HashMap::new(),
            eventos: vec![evento("Primer parcial", Some("1001"))],
            material: lista(vec![("1001", vec![carpeta("Unidad 1", vec![("Clase 1", vec![elemento("60001")])])])]),
            textos: HashMap::new(),
            publicaciones: HashMap::new(),
            errores_de_la_principal: vec![],
            falla: None,
            frena: None,
            corta: None,
            cambia_la_base: None,
        }
    }

    fn abrir(&mut self, pagina: String) -> Result<(), ErrorDeLectura> {
        self.abiertas.push(pagina.clone());
        if let Some((donde, cancelar)) = &self.corta {
            if *donde == pagina {
                cancelar.cancel();
            }
        }
        if let Some((donde, base, sql)) = &self.cambia_la_base {
            if *donde == pagina {
                base.lock().unwrap().conexion().execute_batch(sql).unwrap();
            }
        }
        if self.falla.as_ref() == Some(&pagina) {
            return Err(ErrorDeLectura::Pagina(ErrorDePagina::Inesperada("la página cambió".into())));
        }
        if self.frena.as_ref() == Some(&pagina) {
            let motivo = "Freno de emergencia activado: MIeL respondió 503 (servicio no disponible).".into();
            return Err(ErrorDeLectura::Pedido(ErrorDePedido::Frenado(motivo)));
        }
        Ok(())
    }
}

impl PaginasDeMiel for PaginasFalsas {
    async fn pagina_principal(&mut self, _: &CancellationToken) -> Result<PaginaPrincipal, ErrorDeLectura> {
        self.abrir("principal".into())?;
        if !self.errores_de_la_principal.is_empty() {
            return Err(self.errores_de_la_principal.remove(0));
        }
        Ok(PaginaPrincipal { comisiones: self.comisiones.clone(), nombre: self.nombre.clone() })
    }

    async fn bandeja(&mut self, id: &str, _: &CancellationToken) -> Result<BandejaDeEntrada, ErrorDeLectura> {
        self.abrir(format!("mensajes {id}"))?;
        Ok(BandejaDeEntrada { mensajes: self.bandejas.get(id).cloned().unwrap_or_default(), paginas: 1 })
    }

    async fn temas(&mut self, id: &str, _: &CancellationToken) -> Result<Vec<TemaForo>, ErrorDeLectura> {
        self.abrir(format!("foro {id}"))?;
        Ok(self.temas.get(id).cloned().unwrap_or_default())
    }

    async fn practicas(&mut self, id: &str, _: &CancellationToken) -> Result<Vec<Practica>, ErrorDeLectura> {
        self.abrir(format!("practicas {id}"))?;
        Ok(self.practicas.get(id).cloned().unwrap_or_default())
    }

    async fn practica(&mut self, comision: &str, id: &str, _: &CancellationToken) -> Result<Vec<PasoHistorial>, ErrorDeLectura> {
        self.abrir(format!("practica {comision}/{id}"))?;
        Ok(self.historiales.get(&format!("{comision}/{id}")).cloned().unwrap_or_default())
    }

    async fn calendario(&mut self, _: &CancellationToken) -> Result<Vec<Evento>, ErrorDeLectura> {
        self.abrir("calendario".into())?;
        Ok(self.eventos.clone())
    }

    async fn material(&mut self, id: &str, _: &CancellationToken) -> Result<Vec<CarpetaMaterial>, ErrorDeLectura> {
        self.abrir(format!("material {id}"))?;
        Ok(self.material.get(id).cloned().unwrap_or_default())
    }

    async fn mensaje(&mut self, _: &str, id: &str, _: &CancellationToken) -> Result<MensajeCompleto, ErrorDeLectura> {
        self.abrir(format!("mensaje {id}"))?;
        Ok(MensajeCompleto {
            id: id.into(),
            asunto: "Aviso".into(),
            remitente: "Docente, Ana".into(),
            rol: "Tutor/a".into(),
            fecha: "2026-10-01T10:00:00".into(),
            texto: self.textos.get(id).cloned().unwrap_or_else(|| "Texto del mensaje".into()),
        })
    }

    async fn tema(&mut self, _: &str, id: &str, _: &CancellationToken) -> Result<Vec<PublicacionForo>, ErrorDeLectura> {
        self.abrir(format!("tema {id}"))?;
        Ok(self.publicaciones.get(id).cloned().unwrap_or_default())
    }
}

/// Una vuelta con su base, su reloj y su MIeL de mentira. Todas las del test usan la misma `Vuelta`,
/// como en la app.
struct Prueba {
    base: Arc<Mutex<Base>>,
    ahora: Arc<Mutex<DateTime<FixedOffset>>>,
    azar: Arc<Mutex<f64>>,
    esperas: Arc<Mutex<Vec<u128>>>,
    recuperaciones: Arc<AtomicU32>,
    recupera: bool,
    paginas: PaginasFalsas,
    vuelta: Vuelta,
}

fn prueba(nombre: &str) -> Prueba {
    let carpeta = std::env::temp_dir().join(format!("colmena-vuelta-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let ahora = Arc::new(Mutex::new(DateTime::parse_from_rfc3339("2026-10-14T13:00:00.000Z").unwrap()));
    let compartido = ahora.clone();
    let reloj: Reloj = Arc::new(move || *compartido.lock().unwrap());
    let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
    let esperas = Arc::new(Mutex::new(vec![]));
    let anotadas = esperas.clone();
    let esperar: Esperar = Box::new(move |espera| {
        anotadas.lock().unwrap().push(espera.as_millis());
        Box::pin(async {})
    });
    let azar = Arc::new(Mutex::new(0.5));
    let valor = azar.clone();
    let vuelta = Vuelta::new(Guardado::new(base.clone(), reloj.clone()), reloj, esperar, Box::new(move || *valor.lock().unwrap()));
    Prueba {
        base,
        ahora,
        azar,
        esperas,
        recuperaciones: Arc::new(AtomicU32::new(0)),
        recupera: true,
        paginas: PaginasFalsas::new(),
        vuelta,
    }
}

impl Prueba {
    async fn vuelta(&mut self) -> Result<Resumen, ErrorDeVuelta> {
        self.vuelta_con(&CancellationToken::new()).await
    }

    async fn vuelta_con(&mut self, cancelar: &CancellationToken) -> Result<Resumen, ErrorDeVuelta> {
        let recuperaciones = self.recuperaciones.clone();
        let recupera = self.recupera;
        let recuperar = async move || {
            recuperaciones.fetch_add(1, Ordering::SeqCst);
            recupera
        };
        self.vuelta.correr(&mut self.paginas, recuperar, cancelar).await
    }

    /// Corre la primera vuelta, que deja todo como punto de partida, y limpia las anotaciones.
    async fn despues_de_la_primera(&mut self) {
        self.vuelta().await.unwrap();
        self.limpiar();
        self.avanzar_minutos(20);
    }

    fn limpiar(&mut self) {
        self.paginas.abiertas.clear();
        self.esperas.lock().unwrap().clear();
    }

    fn avanzar_minutos(&self, minutos: i64) {
        *self.ahora.lock().unwrap() += Duration::minutes(minutos);
    }

    fn abiertas(&self) -> Vec<&str> {
        self.paginas.abiertas.iter().map(String::as_str).collect()
    }

    fn abiertas_que_empiezan(&self, prefijo: &str) -> Vec<&str> {
        self.abiertas().into_iter().filter(|p| p.starts_with(prefijo)).collect()
    }

    fn contar(&self, tabla: &str, donde: &str) -> i64 {
        let consulta = format!("SELECT COUNT(*) FROM {tabla} WHERE {donde}");
        self.base.lock().unwrap().conexion().query_row(&consulta, [], |f| f.get(0)).unwrap()
    }

    fn texto(&self, consulta: &str) -> Vec<String> {
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(consulta).unwrap();
        consulta.query_map([], |f| f.get::<_, String>(0)).unwrap().map(Result::unwrap).collect()
    }
}

fn resumen(paginas: i64, novedades: i64, completa: bool) -> Resumen {
    Resumen { paginas, novedades, completa }
}

fn fallidas(resultado: Result<Resumen, ErrorDeVuelta>) -> (Vec<String>, Resumen) {
    match resultado {
        Err(ErrorDeVuelta::Incompleta { fallidas, resumen }) => (fallidas, resumen),
        otro => panic!("se esperaba una vuelta incompleta: {otro:?}"),
    }
}

#[tokio::test]
async fn la_primera_vuelta_guarda_el_nombre_de_la_persona() {
    let mut p = prueba("nombre");
    p.vuelta().await.unwrap();
    assert_eq!(p.base.lock().unwrap().ajuste("nombre").unwrap().as_deref(), Some("PRUEBA, ALUMNO"));
}

#[tokio::test]
async fn la_primera_vuelta_lee_todas_las_secciones_de_la_carrera_y_abre_lo_previo() {
    let mut p = prueba("primera");

    let resumen_de_la_vuelta = p.vuelta().await.unwrap();

    let mut abiertas = p.abiertas();
    assert_eq!(abiertas[0], "principal");
    abiertas.sort();
    let esperadas = [
        "calendario", "foro 1001", "foro 1002", "material 1001", "material 1002", "mensaje 70001", "mensajes 1001", "mensajes 1002",
        "practicas 1001", "practicas 1002", "principal", "tema 80001",
    ];
    assert_eq!(abiertas, esperadas);
    assert_eq!(resumen_de_la_vuelta, resumen(12, 0, true));
}

#[tokio::test]
async fn no_sigue_las_comisiones_que_no_son_de_la_carrera() {
    let mut p = prueba("no-carrera");
    p.vuelta().await.unwrap();
    assert_eq!(p.contar("comisiones", "id = '9001' AND seguida = 0"), 1);
    assert!(p.abiertas().iter().all(|pagina| !pagina.ends_with("9001")));
}

#[tokio::test]
async fn lo_que_ya_estaba_queda_como_punto_de_partida() {
    let mut p = prueba("punto-de-partida");
    p.vuelta().await.unwrap();
    assert_eq!(p.contar("mensajes", "previo = 1"), 1);
    assert_eq!(p.contar("foro_temas", "previo = 1"), 1);
    assert_eq!(p.contar("practicas", "previo = 1"), 2);
    assert_eq!(p.contar("eventos", "previo = 1"), 1);
}

#[tokio::test]
async fn espera_entre_3_y_15_segundos_antes_de_cada_pagina_menos_la_principal() {
    let mut p = prueba("esperas");
    p.vuelta().await.unwrap();
    assert_eq!(*p.esperas.lock().unwrap(), vec![9000; 11]);
}

#[tokio::test]
async fn si_no_cambio_ningun_contador_termina_con_un_solo_pedido() {
    let mut p = prueba("sin-cambios");
    p.despues_de_la_primera().await;

    assert_eq!(p.vuelta().await.unwrap(), resumen(1, 0, false));
    assert_eq!(p.abiertas(), ["principal"]);
    assert!(p.esperas.lock().unwrap().is_empty());
}

#[tokio::test]
async fn si_sube_el_contador_de_mensajes_entra_a_esa_bandeja_y_abre_el_nuevo() {
    let mut p = prueba("mensaje-nuevo");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 1, 0);
    p.paginas.bandejas.insert("1001".into(), vec![MensajeResumen { asunto: "Cambio de aula".into(), ..mensaje("70002") }, mensaje("70001")]);

    assert_eq!(p.vuelta().await.unwrap(), resumen(3, 1, false));
    assert_eq!(p.abiertas(), ["principal", "mensajes 1001", "mensaje 70002"]);
    assert_eq!(p.contar("mensajes", "id = '70002' AND asunto = 'Cambio de aula' AND previo = 0 AND leido = 1"), 1);

    // Abrirlo lo marcó como leído en MIeL: el contador vuelve a cero y no se vuelve a entrar.
    p.limpiar();
    p.paginas.comisiones[0] = comision("1001", "2001", 0, 0);
    p.vuelta().await.unwrap();
    assert_eq!(p.abiertas(), ["principal"]);
}

#[tokio::test]
async fn si_el_contador_baja_porque_se_leyo_en_miel_entra_y_actualiza_sin_novedades() {
    let mut p = prueba("contador-baja");
    let viejos: Vec<_> = (0..PREVIO_POR_VUELTA + 2).map(|i| mensaje(&(70100 + i).to_string())).collect();
    p.paginas.comisiones[0] = comision("1001", "2001", viejos.len() as i64, 0);
    p.paginas.bandejas.insert("1001".into(), viejos.clone());
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 0, 0);
    p.paginas.bandejas.insert("1001".into(), viejos.into_iter().map(|m| MensajeResumen { leido: true, ..m }).collect());

    let resultado = p.vuelta().await.unwrap();

    assert_eq!(&p.abiertas()[..2], ["principal", "mensajes 1001"]);
    assert_eq!(resultado.novedades, 0);
    assert_eq!(p.contar("mensajes", "leido = 0"), 0);
}

#[tokio::test]
async fn un_tema_del_foro_con_mensajes_nuevos_cuenta_como_novedad() {
    let mut p = prueba("tema-nuevo");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 0, 2);
    p.paginas.temas.insert("1001".into(), vec![tema("80001", 5, "2026-10-14T09:30:00"), tema("80002", 3, "2026-10-10T10:00:00")]);

    let resultado = p.vuelta().await.unwrap();

    assert_eq!(p.abiertas(), ["principal", "foro 1001", "tema 80001", "tema 80002"]);
    assert_eq!(resultado.novedades, 2);
    let cambio = iso(*p.ahora.lock().unwrap());
    assert_eq!(p.contar("foro_temas", &format!("id = '80001' AND mensajes = 5 AND cambio_el = '{cambio}'")), 1);
}

#[tokio::test]
async fn recorre_las_materias_en_otro_orden_segun_el_azar() {
    let mut ordenes = std::collections::HashSet::new();
    for (i, valor) in [0.0, 0.99].into_iter().enumerate() {
        let mut p = prueba(&format!("orden-{i}"));
        *p.azar.lock().unwrap() = valor;
        p.vuelta().await.unwrap();
        ordenes.insert(p.abiertas_que_empiezan("mensajes").join(","));
    }
    assert_eq!(ordenes.len(), 2);
}

#[tokio::test]
async fn las_practicas_y_el_calendario_se_revisan_cada_cuatro_horas() {
    let mut p = prueba("cada-cuatro-horas");
    p.despues_de_la_primera().await;
    p.avanzar_minutos(3 * 60);
    assert!(!p.vuelta().await.unwrap().completa);
    p.limpiar();

    p.avanzar_minutos(60);
    let resultado = p.vuelta().await.unwrap();

    assert_eq!(p.abiertas(), ["principal", "practicas 1001", "practicas 1002", "calendario"]);
    assert_eq!(resultado, resumen(4, 0, true));
}

#[tokio::test]
async fn la_de_una_comision_con_una_entrega_sin_confirmar_se_lee_en_la_vuelta_siguiente_sin_esperar_la_revision_completa() {
    let mut p = prueba("practicas-a-leer");
    p.despues_de_la_primera().await;
    p.vuelta.con_practicas_a_leer(|| vec!["1002".into()]);

    assert!(!p.vuelta().await.unwrap().completa);
    assert_eq!(p.abiertas(), ["principal", "practicas 1002"]);
}

#[tokio::test]
async fn una_practica_nueva_una_correccion_y_un_evento_nuevo_cuentan_como_novedad() {
    let mut p = prueba("novedades-completas");
    p.despues_de_la_primera().await;
    p.avanzar_minutos(4 * 60);
    p.paginas.practicas.insert("1001".into(), vec![Practica { estado: Some("Aprobado".into()), ..practica("90001") }, practica("90002")]);
    p.paginas.eventos = vec![evento("Primer parcial", Some("1001")), evento("Recuperatorio", Some("1002"))];

    assert_eq!(p.vuelta().await.unwrap().novedades, 3);
    let cambio = iso(*p.ahora.lock().unwrap());
    assert_eq!(p.contar("practicas", &format!("id = '90001' AND estado = 'Aprobado' AND previo = 1 AND cambio_el = '{cambio}'")), 1);
    assert_eq!(p.contar("eventos", "nombre = 'Recuperatorio' AND previo = 0"), 1);
}

#[tokio::test]
async fn un_evento_que_cambia_de_fecha_no_queda_repetido_y_uno_cancelado_desaparece() {
    let mut p = prueba("eventos");
    p.paginas.eventos = vec![evento("Primer parcial", Some("1001")), evento("Estudiar", None)];
    p.despues_de_la_primera().await;
    p.avanzar_minutos(4 * 60);
    p.paginas.eventos = vec![Evento { fecha: "2026-11-06".into(), ..evento("Primer parcial", Some("1001")) }];

    assert_eq!(p.vuelta().await.unwrap().novedades, 1);
    assert_eq!(p.texto("SELECT nombre || ' ' || fecha || ' ' || previo FROM eventos"), ["Primer parcial 2026-11-06 0"]);
}

#[tokio::test]
async fn si_la_fecha_de_la_ultima_revision_completa_es_ilegible_la_hace_de_nuevo() {
    let mut p = prueba("revision-ilegible");
    p.despues_de_la_primera().await;
    let consulta = "UPDATE ajustes SET valor = 'cualquier cosa' WHERE clave = 'ultima_revision_completa'";
    p.base.lock().unwrap().escribir(|tx| tx.execute(consulta, [])).unwrap();

    assert!(p.vuelta().await.unwrap().completa);
}

#[tokio::test]
async fn guarda_los_eventos_personales_y_descarta_los_de_comisiones_que_no_se_siguen() {
    let mut p = prueba("eventos-seguidas");
    p.paginas.eventos = vec![evento("Tutoría grupal", Some("9001")), evento("Estudiar", None), evento("Primer parcial", Some("1001"))];

    p.vuelta().await.unwrap();

    assert_eq!(p.texto("SELECT nombre FROM eventos ORDER BY nombre"), ["Estudiar", "Primer parcial"]);
}

#[tokio::test]
async fn una_comision_nueva_se_agrega_y_su_contenido_queda_como_punto_de_partida() {
    let mut p = prueba("comision-nueva");
    p.despues_de_la_primera().await;
    p.paginas.comisiones.push(comision("1003", "2003", 2, 0));
    p.paginas.bandejas.insert("1003".into(), vec![mensaje("70010"), mensaje("70011")]);

    let resultado = p.vuelta().await.unwrap();

    let esperadas = ["principal", "mensajes 1003", "mensaje 70011", "mensaje 70010", "foro 1003", "practicas 1003", "material 1003"];
    assert_eq!(p.abiertas(), esperadas);
    assert_eq!(resultado.novedades, 0);
    assert_eq!(p.contar("mensajes", "comision_id = '1003' AND previo = 1"), 2);
}

#[tokio::test]
async fn una_comision_que_ya_no_esta_en_miel_se_borra_con_todos_sus_datos() {
    let mut p = prueba("comision-borrada");
    p.despues_de_la_primera().await;
    p.paginas.comisiones.retain(|c| c.id != "1001");

    p.vuelta().await.unwrap();

    assert_eq!(p.texto("SELECT id FROM comisiones ORDER BY id"), ["1002", "9001"]);
    for tabla in ["mensajes", "foro_temas", "material", "eventos"] {
        assert_eq!(p.contar(tabla, "1 = 1"), 0, "{tabla}");
    }
    assert_eq!(p.contar("practicas", "comision_id = '1001'"), 0);
}

#[tokio::test]
async fn si_miel_no_muestra_ninguna_materia_no_borra_nada() {
    let mut p = prueba("sin-materias");
    p.despues_de_la_primera().await;
    p.paginas.comisiones.clear();

    p.vuelta().await.unwrap();

    assert_eq!(p.contar("comisiones", "1 = 1"), 3);
    assert_eq!(p.contar("mensajes", "1 = 1"), 1);
}

#[tokio::test]
async fn el_material_se_lee_la_primera_vez_y_despues_una_vez_por_dia() {
    let mut p = prueba("material-por-dia");
    p.despues_de_la_primera().await;
    p.vuelta().await.unwrap();
    assert!(p.abiertas_que_empiezan("material").is_empty());

    p.avanzar_minutos(24 * 60);
    p.vuelta().await.unwrap();
    let mut material = p.abiertas_que_empiezan("material");
    material.sort();
    assert_eq!(material, ["material 1001", "material 1002"]);
}

#[tokio::test]
async fn recupera_la_sesion_una_vez_y_vuelve_a_pedir_la_pagina_principal() {
    let mut p = prueba("recupera");
    p.paginas.errores_de_la_principal = vec![ErrorDeLectura::Pagina(ErrorDePagina::SinSesion)];

    let resultado = p.vuelta().await.unwrap();

    assert_eq!(p.recuperaciones.load(Ordering::SeqCst), 1);
    assert_eq!(&p.abiertas()[..2], ["principal", "principal"]);
    assert!(resultado.completa);
}

#[tokio::test]
async fn si_no_puede_recuperar_la_sesion_la_vuelta_falla_sin_pedir_nada_mas() {
    let mut p = prueba("no-recupera");
    p.paginas.errores_de_la_principal = vec![ErrorDeLectura::Pagina(ErrorDePagina::SinSesion)];
    p.recupera = false;

    let resultado = p.vuelta().await;

    assert!(matches!(resultado, Err(ErrorDeVuelta::Lectura(ErrorDeLectura::Pagina(ErrorDePagina::SinSesion)))));
    assert_eq!(p.abiertas(), ["principal"]);
}

#[tokio::test]
async fn si_la_principal_sigue_sin_leerse_despues_de_recuperar_la_sesion_avisa() {
    let mut p = prueba("sigue-sin-leerse");
    let cambio = || ErrorDeLectura::Pagina(ErrorDePagina::Inesperada("cambió".into()));
    p.paginas.errores_de_la_principal = vec![cambio(), cambio()];

    assert!(matches!(p.vuelta().await, Err(ErrorDeVuelta::Lectura(ErrorDeLectura::Pagina(ErrorDePagina::Inesperada(_))))));
    assert_eq!(p.recuperaciones.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn si_una_seccion_no_se_puede_leer_sigue_con_las_demas_y_avisa_cuales_fallaron() {
    let mut p = prueba("seccion-falla");
    p.paginas.falla = Some("foro 1001".into());

    let resultado = p.vuelta().await;
    let error = resultado.as_ref().map(|_| ()).unwrap_err().to_string();
    let (fallidas, resumen_de_la_vuelta) = fallidas(resultado);

    assert_eq!(fallidas, ["foro de Materia 1001 (No se pudo leer la página de MIeL: la página cambió)"]);
    assert_eq!(error, "No se pudo leer una sección: foro de Materia 1001 (No se pudo leer la página de MIeL: la página cambió)");
    assert_eq!(resumen_de_la_vuelta, resumen(11, 0, true));
    assert!(p.abiertas().contains(&"calendario"));
    assert_eq!(p.contar("mensajes", "1 = 1"), 1);
    assert_eq!(p.contar("eventos", "1 = 1"), 1);
}

#[tokio::test]
async fn si_no_se_puede_calcular_que_abrir_despues_de_una_seccion_cuenta_como_fallida_y_sigue() {
    let mut p = prueba("despues-falla");
    // Sin la columna `texto`, se guarda la bandeja pero no se pueden buscar los mensajes por abrir.
    p.paginas.cambia_la_base = Some(("mensajes 1001".into(), p.base.clone(), "ALTER TABLE mensajes RENAME COLUMN texto TO otro"));

    let (fallidas, _) = fallidas(p.vuelta().await);

    assert!(fallidas.iter().any(|f| f.starts_with("mensajes de Materia 1001 (")), "{fallidas:?}");
    assert!(p.abiertas().contains(&"calendario"));
    assert_eq!(p.contar("mensajes", "1 = 1"), 1);
}

#[tokio::test]
async fn una_seccion_que_falla_se_reintenta_en_la_vuelta_siguiente_sin_repetir_la_revision_completa() {
    let mut p = prueba("reintenta-seccion");
    p.paginas.falla = Some("foro 1001".into());
    let _ = p.vuelta().await;
    p.limpiar();
    p.paginas.falla = None;
    p.avanzar_minutos(20);

    assert_eq!(p.vuelta().await.unwrap(), resumen(3, 0, false));
    assert_eq!(p.abiertas(), ["principal", "foro 1001", "tema 80001"]);
}

#[tokio::test]
async fn si_salta_el_freno_la_vuelta_termina_ahi_sin_pedir_las_demas_secciones() {
    let mut p = prueba("freno");
    *p.azar.lock().unwrap() = 0.99;
    p.paginas.frena = Some("mensajes 1001".into());

    let resultado = p.vuelta().await;

    assert!(matches!(&resultado, Err(ErrorDeVuelta::Lectura(lectura)) if lectura.es_del_freno()));
    assert_eq!(*p.abiertas().last().unwrap(), "mensajes 1001");
    assert!(!p.abiertas().contains(&"calendario"));
}

#[tokio::test]
async fn al_cortarse_no_pide_mas_paginas() {
    let mut p = prueba("cortada");
    let cancelar = CancellationToken::new();
    cancelar.cancel();

    assert!(matches!(p.vuelta_con(&cancelar).await, Err(ErrorDeVuelta::Cortada)));
    assert_eq!(p.abiertas(), ["principal"]);
}

/// Lo que hace cerrar sesión con una página en camino: corta la vuelta y borra los datos de la cuenta.
#[tokio::test]
async fn si_una_pagina_llega_despues_de_cerrar_sesion_la_otra_cuenta_no_hereda_nada() {
    for donde in ["principal", "calendario"] {
        let mut p = prueba(&format!("cerrar-sesion-{donde}"));
        let datos = DatosEnLaBase(p.base.clone());
        datos.reclamar("alumno").unwrap();
        p.paginas.eventos = vec![evento("Estudiar para el parcial", None)];
        let cancelar = CancellationToken::new();
        p.paginas.corta = Some((donde.to_string(), cancelar.clone()));

        assert!(matches!(p.vuelta_con(&cancelar).await, Err(ErrorDeVuelta::Cortada)), "{donde}");
        datos.borrar().unwrap();
        datos.reclamar("otra").unwrap();

        assert_eq!(p.contar("comisiones", "1 = 1"), 0, "{donde}");
        assert_eq!(p.contar("eventos", "1 = 1"), 0, "{donde}");
    }
}

#[tokio::test]
async fn lo_ya_entregado_o_corregido_se_abre_una_vez_para_buscar_plazos_sin_ser_novedad() {
    let mut p = prueba("detalle-previo");
    p.paginas.practicas.insert("1001".into(), vec![corregida("90001", "2026-10-12T18:30:00")]);
    p.paginas.historiales.insert("1001/90001".into(), historial());

    assert_eq!(p.vuelta().await.unwrap().novedades, 0);
    assert_eq!(p.abiertas_que_empiezan("practica "), ["practica 1001/90001"]);
    assert_eq!(p.contar("practica_historial", "1 = 1"), 2);

    p.limpiar();
    p.avanzar_minutos(4 * 60);
    p.vuelta().await.unwrap();
    assert!(p.abiertas_que_empiezan("practica ").is_empty());
}

fn historial() -> Vec<PasoHistorial> {
    vec![
        PasoHistorial::Correccion {
            fecha: "2026-10-06T18:30:00".into(),
            estado: Some("A CORREGIR".into()),
            nota: Some("4".into()),
            observaciones: Some("Entregar antes del 24/10.".into()),
            corrector: Some("DOCENTE, ANA".into()),
        },
        PasoHistorial::Entrega { numero: Some(1), fecha: "2026-10-03T21:05:40".into(), archivo: Some("tp.pdf".into()), grupo: None, mensaje: None },
    ]
}

#[tokio::test]
async fn cuando_cambia_la_correccion_abre_el_detalle_enseguida_y_guarda_el_historial() {
    let mut p = prueba("detalle-cambia");
    p.despues_de_la_primera().await;
    p.paginas.practicas.insert("1001".into(), vec![corregida("90001", "2026-10-06T18:30:00")]);
    p.paginas.historiales.insert("1001/90001".into(), historial());
    p.avanzar_minutos(4 * 60);

    let resultado = p.vuelta().await.unwrap();

    let abiertas = p.abiertas();
    let lista = abiertas.iter().position(|a| *a == "practicas 1001").unwrap();
    assert_eq!(abiertas[lista + 1], "practica 1001/90001");
    let guardado = p.texto("SELECT tipo || ' ' || fecha FROM practica_historial ORDER BY fecha DESC");
    assert_eq!(guardado, ["correccion 2026-10-06T18:30:00", "entrega 2026-10-03T21:05:40"]);
    // La corrección en la lista y las dos del historial.
    assert_eq!(resultado.novedades, 3);

    p.limpiar();
    p.avanzar_minutos(4 * 60);
    p.vuelta().await.unwrap();
    assert!(!p.abiertas().contains(&"practica 1001/90001"));
}

#[tokio::test]
async fn una_practica_sin_entregas_ni_correcciones_no_se_abre() {
    let mut p = prueba("practica-sin-nada");
    p.despues_de_la_primera().await;
    p.paginas.practicas.insert("1001".into(), vec![practica("90001"), practica("90002")]);
    p.avanzar_minutos(4 * 60);

    p.vuelta().await.unwrap();

    assert!(p.abiertas_que_empiezan("practica ").is_empty());
}

#[tokio::test]
async fn si_el_detalle_no_se_puede_leer_lo_reintenta_sin_releer_la_lista() {
    let mut p = prueba("detalle-falla");
    p.despues_de_la_primera().await;
    p.paginas.practicas.insert("1001".into(), vec![corregida("90001", "2026-10-06T18:30:00")]);
    p.paginas.falla = Some("practica 1001/90001".into());
    p.avanzar_minutos(4 * 60);
    let _ = p.vuelta().await;

    p.paginas.falla = None;
    p.limpiar();
    p.avanzar_minutos(20);
    p.vuelta().await.unwrap();

    assert_eq!(p.abiertas(), ["principal", "practica 1001/90001"]);
}

#[tokio::test]
async fn guarda_el_texto_y_el_rol_de_cada_mensaje_nuevo() {
    let mut p = prueba("texto-del-mensaje");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 1, 0);
    p.paginas.bandejas.insert("1001".into(), vec![mensaje("70002"), mensaje("70001")]);
    p.paginas.textos.insert("70002".into(), "La entrega del TP 1 es el viernes 17/10.".into());

    p.vuelta().await.unwrap();

    assert_eq!(p.texto("SELECT rol || ' | ' || texto FROM mensajes WHERE id = '70002'"), ["Tutor/a | La entrega del TP 1 es el viernes 17/10."]);
}

#[tokio::test]
async fn lo_de_la_primera_lectura_se_abre_para_buscar_plazos_pero_sigue_siendo_lo_previo() {
    let mut p = prueba("previo-se-abre");
    p.vuelta().await.unwrap();

    let abiertas: Vec<_> = p.abiertas().into_iter().filter(|a| a.starts_with("mensaje ") || a.starts_with("tema ")).collect();
    assert_eq!(abiertas, ["mensaje 70001", "tema 80001"]);
    assert_eq!(p.contar("mensajes", "id = '70001' AND texto = 'Texto del mensaje' AND previo = 1"), 1);

    p.limpiar();
    p.avanzar_minutos(20);
    p.vuelta().await.unwrap();
    assert_eq!(p.abiertas(), ["principal"]);
}

#[tokio::test]
async fn de_lo_previo_abre_solo_lo_de_la_ultima_semana() {
    let mut p = prueba("ultima-semana");
    p.paginas.bandejas.insert(
        "1001".into(),
        vec![MensajeResumen { fecha: "2026-10-08".into(), ..mensaje("70002") }, MensajeResumen { fecha: "2026-10-06".into(), ..mensaje("70001") }],
    );
    p.paginas.temas.insert("1001".into(), vec![tema("80001", 3, "2026-10-06T10:00:00")]);
    p.paginas.practicas.insert("1001".into(), vec![Practica { entrega: Some("2026-10-05T21:05:40".into()), ..practica("90001") }]);

    p.vuelta().await.unwrap();

    let abiertas: Vec<_> = p.abiertas().into_iter().filter(|a| ["mensaje ", "tema ", "practica "].iter().any(|x| a.starts_with(x))).collect();
    assert_eq!(abiertas, ["mensaje 70002"]);
}

#[tokio::test]
async fn de_lo_previo_abre_como_mucho_4_por_vuelta_y_despues_de_lo_nuevo() {
    let mut p = prueba("tope-de-lo-previo");
    let viejos: Vec<_> = (0..6).map(|i| MensajeResumen { leido: true, ..mensaje(&(70100 + i).to_string()) }).collect();
    p.paginas.bandejas.insert("1001".into(), viejos.clone());
    p.vuelta().await.unwrap();
    assert_eq!(p.abiertas_que_empiezan("mensaje ").len() as i64, PREVIO_POR_VUELTA);

    p.limpiar();
    p.avanzar_minutos(20);
    p.paginas.comisiones[0] = comision("1001", "2001", 1, 0);
    let nuevo = MensajeResumen { fecha: "2026-10-14".into(), ..mensaje("70200") };
    p.paginas.bandejas.insert("1001".into(), std::iter::once(nuevo).chain(viejos).collect());
    p.vuelta().await.unwrap();

    assert_eq!(p.abiertas_que_empiezan("mensaje "), ["mensaje 70200", "mensaje 70101", "mensaje 70100"]);
}

#[tokio::test]
async fn de_un_tema_guarda_solo_lo_de_docentes_y_no_lo_vuelve_a_abrir_si_no_cambia() {
    let mut p = prueba("publicaciones");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 0, 1);
    p.paginas.temas.insert("1001".into(), vec![TemaForo { sin_leer: 1, ..tema("80001", 5, "2026-10-14T09:30:00") }]);
    p.paginas.publicaciones.insert(
        "80001".into(),
        vec![docente("91", "Tutor/a", "El parcial pasa al 24/10."), docente("92", "Alumno/a", "¿A qué hora?")],
    );
    p.vuelta().await.unwrap();
    p.limpiar();

    p.paginas.comisiones[0] = comision("1001", "2001", 0, 0);
    p.vuelta().await.unwrap();

    assert_eq!(p.texto("SELECT id || ' ' || autor FROM foro_publicaciones"), ["91 Docente, Ana"]);
    assert_eq!(p.abiertas(), ["principal"]);
}

#[tokio::test]
async fn abre_como_mucho_10_por_vuelta_y_deja_el_resto_para_las_siguientes() {
    let mut p = prueba("tope-por-vuelta");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 12, 0);
    p.paginas.bandejas.insert("1001".into(), (0..12).map(|i| mensaje(&(71000 + i).to_string())).collect());

    p.vuelta().await.unwrap();
    assert_eq!(p.abiertas_que_empiezan("mensaje ").len() as i64, ABRIR_POR_VUELTA);
    p.limpiar();

    p.paginas.comisiones[0] = comision("1001", "2001", 2, 0);
    p.avanzar_minutos(20);
    p.vuelta().await.unwrap();

    assert_eq!(p.abiertas(), ["principal", "mensaje 71001", "mensaje 71000"]);
}

#[tokio::test]
async fn si_un_mensaje_no_se_puede_abrir_sigue_con_el_resto_y_lo_reintenta_despues() {
    let mut p = prueba("mensaje-falla");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 2, 0);
    p.paginas.bandejas.insert("1001".into(), vec![mensaje("70003"), mensaje("70002"), mensaje("70001")]);
    p.paginas.falla = Some("mensaje 70003".into());

    let (fallidas, _) = fallidas(p.vuelta().await);

    assert_eq!(fallidas, ["mensaje 70003 de Materia 1001 (No se pudo leer la página de MIeL: la página cambió)"]);
    assert!(p.abiertas().contains(&"mensaje 70002"));

    p.paginas.falla = None;
    p.limpiar();
    p.vuelta().await.unwrap();
    assert!(p.abiertas().contains(&"mensaje 70003"));
}

#[tokio::test]
async fn deja_de_abrir_un_mensaje_que_fallo_3_veces_sin_frenar_a_los_demas() {
    let mut p = prueba("mensaje-abandonado");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 1, 0);
    p.paginas.bandejas.insert("1001".into(), vec![mensaje("70003"), mensaje("70001")]);
    p.paginas.falla = Some("mensaje 70003".into());
    for _ in 0..INTENTOS_POR_PAGINA {
        let _ = p.vuelta().await;
    }
    assert_eq!(p.abiertas().iter().filter(|a| **a == "mensaje 70003").count() as u32, INTENTOS_POR_PAGINA);

    p.limpiar();
    p.paginas.comisiones[0] = comision("1001", "2001", 2, 0);
    p.paginas.bandejas.insert("1001".into(), vec![mensaje("70004"), mensaje("70003"), mensaje("70001")]);
    p.vuelta().await.unwrap();

    assert_eq!(p.abiertas(), ["principal", "mensajes 1001", "mensaje 70004"]);
}

#[tokio::test]
async fn el_freno_no_cuenta_como_intento_fallido() {
    let mut p = prueba("freno-no-cuenta");
    p.despues_de_la_primera().await;
    p.paginas.comisiones[0] = comision("1001", "2001", 1, 0);
    p.paginas.bandejas.insert("1001".into(), vec![mensaje("70003"), mensaje("70001")]);
    p.paginas.frena = Some("mensaje 70003".into());
    for _ in 0..INTENTOS_POR_PAGINA {
        let _ = p.vuelta().await;
    }

    p.paginas.frena = None;
    p.limpiar();
    p.vuelta().await.unwrap();

    assert!(p.abiertas().contains(&"mensaje 70003"));
}
