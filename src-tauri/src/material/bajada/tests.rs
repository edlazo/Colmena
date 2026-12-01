//! Los casos de `tests/material-sync.test.ts`.

use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

use chrono::{DateTime, FixedOffset, Local};
use tokio::sync::Notify;

use super::*;
use crate::base::{Base, Reloj};
use crate::cifrado::clave_nueva;
use crate::cliente::ErrorDeLectura;
use crate::freno::Clase;
use crate::guardado::Guardado;
use crate::material::Archivos;
use crate::paginas::{CarpetaMaterial, Comision, ElementoMaterial, SeccionMaterial, SinLeer, TipoDeElemento};

/// MIeL de mentira: anota lo que le piden, falla con los archivos que se le digan, puede retener una bajada hasta
/// que se la suelte y puede cortar la bajada en el primer pedido.
#[derive(Default)]
struct MielFalso {
    pedidos: Mutex<Vec<(String, Clase)>>,
    fallan: Mutex<HashSet<String>>,
    retener: AtomicBool,
    soltar: Notify,
    cortar_en_el_primero: AtomicBool,
    bajada: OnceLock<Arc<BajadaDelMaterial<&'static MielFalso>>>,
}

impl PaginasDelMaterial for &'static MielFalso {
    async fn bajar(&self, ruta: &str, clase: Clase, cancelar: &CancellationToken) -> Result<Vec<u8>, ErrorDeLectura> {
        let primero = {
            let mut pedidos = self.pedidos.lock().unwrap();
            pedidos.push((ruta.into(), clase));
            pedidos.len() == 1
        };
        if self.retener.swap(false, Ordering::SeqCst) {
            self.soltar.notified().await;
        }
        if primero && self.cortar_en_el_primero.load(Ordering::SeqCst) {
            self.bajada.get().unwrap().cortar();
        }
        if cancelar.is_cancelled() {
            return Err(ErrorDePedido::Cancelado.into());
        }
        if self.fallan.lock().unwrap().contains(ruta) {
            return Err(ErrorDePedido::Inesperada("MIeL respondió 404 al bajar el archivo".into()).into());
        }
        Ok(vec![1])
    }

    async fn retomar_la_sesion(&self) -> bool {
        true
    }
}

fn comision(id: &str) -> Comision {
    let sin_leer = SinLeer { mensajes: 0, foro: 0 };
    Comision { id: id.into(), nombre: format!("Materia {id}"), codigo: "2001".into(), comision: "01".into(), rol: "Alumno/a".into(), sin_leer }
}

fn ruta(id: &str) -> String {
    format!("/contenido/event/descargarElemento/comision/1/a/a{id}.pdf/id/{id}")
}

fn materia(ids: &[&str]) -> Vec<CarpetaMaterial> {
    let elementos = ids
        .iter()
        .map(|id| ElementoMaterial {
            id: id.to_string(),
            tipo: TipoDeElemento::Archivo,
            nombre: format!("Archivo {id}"),
            descripcion: None,
            lectura: "Obligatoria".into(),
            subida: "2026-08-10".into(),
            bytes: Some(1024),
            url: ruta(id),
            archivo: Some(format!("a{id}.pdf")),
        })
        .collect();
    vec![CarpetaMaterial { nombre: "Unidad 1".into(), descripcion: None, secciones: vec![SeccionMaterial { nombre: "Clase 1".into(), descripcion: None, elementos }] }]
}

/// Lo que se ve de afuera: la vuelta, el día y lo que avisa la bajada.
#[derive(Default)]
struct Afuera {
    vuelta_corriendo: AtomicBool,
    pedidos_de_hoy: AtomicU32,
    lugar_en_la_vuelta: AtomicU32,
    esperas: Mutex<Vec<Duration>>,
    /// Lo que se veía como "bajando" cada vez que cambió algo.
    visto: Mutex<Vec<String>>,
    cargadas: Mutex<Vec<String>>,
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    guardado: Guardado,
    miel: &'static MielFalso,
    afuera: Arc<Afuera>,
    bajada: Arc<BajadaDelMaterial<&'static MielFalso>>,
    raiz: std::path::PathBuf,
}

fn prueba(nombre: &str) -> Prueba {
    let raiz = std::env::temp_dir().join(format!("colmena-bajada-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    let ahora: DateTime<FixedOffset> = DateTime::parse_from_rfc3339("2026-10-28T12:00:00.000Z").unwrap();
    let reloj: Reloj = Arc::new(move || ahora);
    let base = Arc::new(Mutex::new(Base::abrir(raiz.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
    let guardado = Guardado::new(base.clone(), reloj);
    let miel: &'static MielFalso = Box::leak(Box::default());
    let afuera = Arc::new(Afuera { lugar_en_la_vuelta: AtomicU32::new(40), ..Afuera::default() });
    let bajador = Bajador::new(
        base.clone(),
        miel,
        Archivos::new(raiz.join("material")),
        Archivos::new(raiz.join("material-texto")),
        Arc::new(move || ahora.with_timezone(&Local)),
    );
    // La bajada se anota a sí misma lo que ve como "bajando": se la conoce recién después de armarla.
    let de_la_bajada: Arc<OnceLock<std::sync::Weak<BajadaDelMaterial<&'static MielFalso>>>> = Arc::default();
    let (a1, a2, a3, a4, a5, a6) = (afuera.clone(), afuera.clone(), afuera.clone(), afuera.clone(), afuera.clone(), afuera.clone());
    let visto_por = de_la_bajada.clone();
    let alrededor = AlrededorDeLaBajada {
        vuelta_corriendo: Box::new(move || a1.vuelta_corriendo.load(Ordering::SeqCst)),
        pedidos_de_hoy: Box::new(move || a2.pedidos_de_hoy.load(Ordering::SeqCst)),
        lugar_en_la_vuelta: Box::new(move || a3.lugar_en_la_vuelta.load(Ordering::SeqCst)),
        al_cambiar: Box::new(move || {
            let bajando = visto_por.get().and_then(std::sync::Weak::upgrade).and_then(|b| b.bajando());
            a4.visto.lock().unwrap().push(bajando.map_or("-".into(), |(_, id)| id));
        }),
        al_cargar: Box::new(move |ids| a5.cargadas.lock().unwrap().push(format!("{} después de {} archivos", ids.join(","), miel.pedidos.lock().unwrap().len()))),
        esperar: Box::new(move |espera| {
            a6.esperas.lock().unwrap().push(espera);
            // La vuelta termina mientras la bajada la espera.
            if espera == MIRAR_LA_VUELTA {
                a6.vuelta_corriendo.store(false, Ordering::SeqCst);
            }
            Box::pin(async {})
        }),
        azar: Mutex::new(Box::new(|| 0.5)),
    };
    let bajada = Arc::new(BajadaDelMaterial::new(bajador, alrededor));
    let _ = de_la_bajada.set(Arc::downgrade(&bajada));
    let _ = miel.bajada.set(bajada.clone());
    guardado.guardar_comisiones(&[comision("1001"), comision("1002")], None).unwrap();
    guardado.guardar_material("1001", &materia(&["1", "2"])).unwrap();
    guardado.guardar_material("1002", &materia(&["3"])).unwrap();
    Prueba { base, guardado, miel, afuera, bajada, raiz }
}

impl Prueba {
    fn pedidos(&self) -> Vec<(String, Clase)> {
        self.miel.pedidos.lock().unwrap().clone()
    }

    fn rutas(&self) -> Vec<String> {
        self.pedidos().into_iter().map(|(ruta, _)| ruta).collect()
    }

    fn olvidar_lo_pedido(&self) {
        self.miel.pedidos.lock().unwrap().clear();
        self.afuera.esperas.lock().unwrap().clear();
    }

    fn cargadas_con_fecha(&self) -> Vec<String> {
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare("SELECT id FROM comisiones WHERE material_bajado_el IS NOT NULL ORDER BY id").unwrap();
        consulta.query_map([], |f| f.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
}

fn rutas(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| ruta(id)).collect()
}

const NUEVE_SEGUNDOS: Duration = Duration::from_secs(9);

#[tokio::test]
async fn la_primera_bajada_baja_todo_de_a_un_archivo_con_espera_y_marcada_para_el_freno() {
    let p = prueba("primera");

    p.bajada.despues_de_la_vuelta().await;

    assert_eq!(p.pedidos(), rutas(&["1", "2", "3"]).into_iter().map(|r| (r, Clase::PrimeraBajada)).collect::<Vec<_>>());
    assert_eq!(*p.afuera.esperas.lock().unwrap(), [NUEVE_SEGUNDOS; 3]);
    assert_eq!(*p.afuera.visto.lock().unwrap(), ["1", "-", "2", "-", "3", "-", "-"]);
    assert_eq!(p.cargadas_con_fecha(), ["1001", "1002"]);
    assert_eq!(fs::read_dir(p.raiz.join("material/1001")).unwrap().count(), 2);
}

#[tokio::test]
async fn cada_materia_avisa_que_esta_cargada_apenas_termina_su_ultimo_archivo() {
    let p = prueba("cargada");

    p.bajada.despues_de_la_vuelta().await;

    assert_eq!(*p.afuera.cargadas.lock().unwrap(), ["1001 después de 2 archivos", "1002 después de 3 archivos"]);
}

#[tokio::test]
async fn si_hay_una_vuelta_corriendo_la_espera_antes_de_seguir() {
    let p = prueba("espera");
    p.afuera.vuelta_corriendo.store(true, Ordering::SeqCst);

    p.bajada.despues_de_la_vuelta().await;

    assert_eq!(p.afuera.esperas.lock().unwrap()[..2], [MIRAR_LA_VUELTA, NUEVE_SEGUNDOS]);
    assert_eq!(p.pedidos().len(), 3);
}

#[tokio::test]
async fn si_se_corta_sigue_despues_de_la_vuelta_siguiente() {
    let p = prueba("cortada");
    p.miel.cortar_en_el_primero.store(true, Ordering::SeqCst);

    p.bajada.despues_de_la_vuelta().await;
    assert_eq!(p.rutas(), rutas(&["1"]));

    p.bajada.despues_de_la_vuelta().await;
    assert_eq!(p.rutas(), rutas(&["1", "1", "2", "3"]));
}

#[tokio::test]
async fn mientras_corre_la_primera_bajada_no_arranca_otra() {
    let p = prueba("una-sola");
    p.miel.retener.store(true, Ordering::SeqCst);

    let primera = p.bajada.despues_de_la_vuelta();
    let otra = p.bajada.despues_de_la_vuelta();
    p.miel.soltar.notify_one();
    tokio::join!(primera, otra);

    assert_eq!(p.rutas(), rutas(&["1", "2", "3"]));
}

/// Con la primera bajada hecha y la materia 1001 con siete archivos nuevos.
async fn con_lo_nuevo(nombre: &str) -> Prueba {
    let p = prueba(nombre);
    p.bajada.despues_de_la_vuelta().await;
    p.olvidar_lo_pedido();
    p.guardado.guardar_material("1001", &materia(&["1", "2", "4", "5", "6", "7", "8", "9", "10"])).unwrap();
    p
}

#[tokio::test]
async fn dentro_de_la_vuelta_baja_como_mucho_cinco_contados_para_la_vuelta() {
    let p = con_lo_nuevo("cinco").await;

    p.bajada.bajar_lo_nuevo(&CancellationToken::new()).await;

    assert_eq!(p.pedidos(), rutas(&["4", "5", "6", "7", "8"]).into_iter().map(|r| (r, Clase::Vuelta)).collect::<Vec<_>>());
}

#[tokio::test]
async fn dentro_de_la_vuelta_no_pasa_de_250_pedidos_en_el_dia() {
    let p = con_lo_nuevo("dia").await;
    p.afuera.pedidos_de_hoy.store(PRESUPUESTO_DEL_DIA - 2, Ordering::SeqCst);
    p.bajada.bajar_lo_nuevo(&CancellationToken::new()).await;
    assert_eq!(p.pedidos().len(), 2);

    p.afuera.pedidos_de_hoy.store(PRESUPUESTO_DEL_DIA + 10, Ordering::SeqCst);
    p.bajada.bajar_lo_nuevo(&CancellationToken::new()).await;
    assert_eq!(p.pedidos().len(), 2);
}

#[tokio::test]
async fn dentro_de_la_vuelta_no_pasa_lo_que_le_queda_a_la_vuelta_en_curso() {
    let p = con_lo_nuevo("lugar").await;
    p.afuera.lugar_en_la_vuelta.store(2, Ordering::SeqCst);
    p.bajada.bajar_lo_nuevo(&CancellationToken::new()).await;
    assert_eq!(p.pedidos().len(), 2);

    p.afuera.lugar_en_la_vuelta.store(0, Ordering::SeqCst);
    p.bajada.bajar_lo_nuevo(&CancellationToken::new()).await;
    assert_eq!(p.pedidos().len(), 2);
}

#[tokio::test]
async fn dentro_de_la_vuelta_un_archivo_que_falla_no_frena_los_demas() {
    let p = con_lo_nuevo("falla").await;
    p.miel.fallan.lock().unwrap().insert(ruta("4"));

    p.bajada.bajar_lo_nuevo(&CancellationToken::new()).await;

    assert_eq!(p.pedidos().len(), 5);
    let intentos: i64 = p.base.lock().unwrap().conexion().query_row("SELECT intentos FROM material WHERE id = '4'", [], |f| f.get(0)).unwrap();
    assert_eq!(intentos, 1);
}

#[tokio::test]
async fn bajar_ahora_baja_en_el_momento_como_pedido_del_usuario_aunque_haya_fallado() {
    let p = prueba("ahora");
    p.miel.fallan.lock().unwrap().insert(ruta("2"));
    p.bajada.despues_de_la_vuelta().await;
    p.miel.fallan.lock().unwrap().clear();
    p.olvidar_lo_pedido();

    p.bajada.bajar_ahora("1001", "2").await.unwrap();
    p.bajada.bajar_ahora("1001", "1").await.unwrap();

    assert_eq!(p.pedidos(), [(ruta("2"), Clase::Manual)]);
}

#[tokio::test]
async fn bajar_ahora_sobre_el_archivo_que_se_esta_bajando_espera_su_turno_y_no_lo_baja_otra_vez() {
    let p = prueba("turno");
    p.miel.retener.store(true, Ordering::SeqCst);
    let primera = p.bajada.despues_de_la_vuelta();
    while p.bajada.bajando() != Some(("1001".into(), "1".into())) {
        tokio::task::yield_now().await;
    }

    let ahora = p.bajada.bajar_ahora("1001", "1");
    p.miel.soltar.notify_one();
    let (_, ahora) = tokio::join!(primera, ahora);

    ahora.unwrap();
    assert_eq!(p.rutas(), rutas(&["1", "2", "3"]));
    assert_eq!(*p.afuera.visto.lock().unwrap(), ["1", "-", "2", "-", "3", "-", "-"]);
}

#[tokio::test]
async fn cerrar_sesion_corta_la_bajada_y_borra_todo_el_material_de_la_pc() {
    let p = prueba("cerrar");
    p.bajada.despues_de_la_vuelta().await;

    p.bajada.cortar();
    p.bajada.borrar_lo_bajado();

    assert!(Archivos::new(p.raiz.join("material")).lista().unwrap().is_empty());
}

#[tokio::test]
async fn una_bajada_que_arranca_despues_de_cortar_no_nace_cortada() {
    let p = prueba("despues-del-corte");
    p.bajada.detener().await;

    p.bajada.despues_de_la_vuelta().await;

    assert_eq!(p.pedidos().len(), 3);
}
