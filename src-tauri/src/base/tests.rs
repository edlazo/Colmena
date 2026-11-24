//! Los casos de `tests/database.test.ts` y `tests/open-database.test.ts`, con archivos de verdad en una
//! carpeta temporal.

use std::sync::Mutex;

use super::*;

fn carpeta(nombre: &str) -> PathBuf {
    let carpeta = std::env::temp_dir().join(format!("colmena-base-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    fs::create_dir_all(&carpeta).unwrap();
    carpeta
}

fn momento(texto: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(texto).unwrap()
}

const INSTALACION: &str = "2026-10-13T12:00:00.000Z";

fn fijo(texto: &'static str) -> Reloj {
    Arc::new(move || momento(texto))
}

/// Una base en una carpeta nueva, con su archivo y su clave.
fn prueba(nombre: &str) -> (PathBuf, [u8; 32]) {
    (carpeta(nombre).join("datos.db"), clave_nueva())
}

fn version(base: &Base) -> usize {
    base.conexion().query_row("PRAGMA user_version", [], |fila| fila.get::<_, i64>(0)).unwrap() as usize
}

fn anotar(base: &mut Base, clave: &str, valor: &str) {
    base.escribir(|tx| tx.execute("INSERT INTO ajustes VALUES (?, ?)", [clave, valor])).unwrap();
}

#[test]
fn crea_una_base_nueva_con_el_esquema_y_la_fecha_de_instalacion() {
    let (archivo, clave) = prueba("nueva");

    let base = Base::abrir(archivo.clone(), clave, fijo(INSTALACION)).unwrap();

    assert_eq!(base.ajuste(INSTALADA_EL).unwrap().as_deref(), Some(INSTALACION));
    assert_eq!(version(&base), MIGRACIONES.len());
    assert!(archivo.exists());
}

#[test]
fn el_esquema_es_el_de_las_migraciones_de_electron() {
    let (archivo, clave) = prueba("esquema");
    let base = Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap();

    let mut consulta = base
        .conexion()
        .prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY rowid")
        .unwrap();
    let sentencias: Vec<String> = consulta.query_map([], |fila| fila.get::<_, String>(0)).unwrap().map(|s| format!("{};", s.unwrap())).collect();

    assert_eq!(format!("{}\n", sentencias.join("\n\n")), include_str!("../../../fixtures/espejo/esquema.sql"));
}

#[test]
fn lo_que_queda_guardado_esta_encriptado() {
    let (archivo, clave) = prueba("encriptada");
    let mut base = Base::abrir(archivo.clone(), clave, fijo(INSTALACION)).unwrap();
    anotar(&mut base, "nota", "entregar el viernes");

    let guardado = fs::read(&archivo).unwrap();

    assert_eq!(&guardado[..4], b"NUDB");
    let texto = String::from_utf8_lossy(&guardado);
    for a_la_vista in ["SQLite format 3", "ajustes", "entregar el viernes", "instalada_el"] {
        assert!(!texto.contains(a_la_vista), "{a_la_vista}");
    }
}

#[test]
fn al_reabrir_recupera_los_datos_conserva_la_fecha_de_instalacion_y_no_vuelve_a_guardar() {
    let (archivo, clave) = prueba("reabrir");
    let mut primera = Base::abrir(archivo.clone(), clave, fijo(INSTALACION)).unwrap();
    anotar(&mut primera, "nota", "entregar el viernes");
    drop(primera);
    // Cada guardado sale distinto: si volviera a guardar, el archivo cambiaría.
    let guardado = fs::read(&archivo).unwrap();

    let segunda = Base::abrir(archivo.clone(), clave, fijo("2027-01-01T00:00:00.000Z")).unwrap();

    assert_eq!(segunda.ajuste("nota").unwrap().as_deref(), Some("entregar el viernes"));
    assert_eq!(segunda.ajuste(INSTALADA_EL).unwrap().as_deref(), Some(INSTALACION));
    assert_eq!(fs::read(&archivo).unwrap(), guardado);
}

#[test]
fn no_abre_con_otra_clave() {
    let (archivo, clave) = prueba("otra-clave");
    Base::abrir(archivo.clone(), clave, fijo(INSTALACION)).unwrap();

    assert!(matches!(Base::abrir(archivo, clave_nueva(), fijo(INSTALACION)), Err(ErrorDeBase::Ilegible)));
}

#[test]
fn lleva_al_esquema_actual_una_base_de_una_version_anterior() {
    let (archivo, clave) = prueba("anterior");
    let mut vieja = Connection::open_in_memory().unwrap();
    vieja.execute_batch(MIGRACIONES[0]).unwrap();
    vieja.execute_batch("PRAGMA user_version = 1").unwrap();
    fs::write(&archivo, sellar_base(&clave, &vieja.serialize(MAIN_DB).unwrap())).unwrap();

    let base = Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap();

    assert_eq!(version(&base), MIGRACIONES.len());
    assert_eq!(base.ajuste(INSTALADA_EL).unwrap().as_deref(), Some(INSTALACION));
}

#[test]
fn una_base_vacia_sin_bytes_es_como_una_nueva() {
    let (archivo, clave) = prueba("sin-bytes");
    fs::write(&archivo, sellar_base(&clave, &[])).unwrap();

    assert_eq!(version(&Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap()), MIGRACIONES.len());
}

#[test]
fn no_toca_una_base_creada_por_una_version_mas_nueva_de_la_app() {
    let (archivo, clave) = prueba("mas-nueva");
    let mut nueva = Connection::open_in_memory().unwrap();
    nueva.execute_batch(&format!("PRAGMA user_version = {}", MIGRACIONES.len() + 1)).unwrap();
    fs::write(&archivo, sellar_base(&clave, &nueva.serialize(MAIN_DB).unwrap())).unwrap();
    let antes = fs::read(&archivo).unwrap();

    let resultado = Base::abrir(archivo.clone(), clave, fijo(INSTALACION));

    assert!(matches!(&resultado, Err(ErrorDeBase::MasNueva)));
    assert!(resultado.err().unwrap().to_string().contains("versión más nueva"));
    assert_eq!(fs::read(&archivo).unwrap(), antes);
}

#[test]
fn escribir_guarda_en_disco_antes_de_terminar() {
    let (archivo, clave) = prueba("escribir");
    let mut base = Base::abrir(archivo.clone(), clave, fijo(INSTALACION)).unwrap();
    let antes = fs::read(&archivo).unwrap();

    let claves = base
        .escribir(|tx| {
            tx.execute("INSERT INTO ajustes VALUES (?, ?)", ["a", "1"])?;
            tx.execute("INSERT INTO ajustes VALUES (?, ?)", ["b", "2"])?;
            let mut consulta = tx.prepare("SELECT clave FROM ajustes WHERE clave IN ('a', 'b') ORDER BY clave")?;
            consulta.query_map([], |fila| fila.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap();

    assert_eq!(claves, ["a", "b"]);
    assert_ne!(fs::read(&archivo).unwrap(), antes);
    let reabierta = Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap();
    assert_eq!(reabierta.ajuste("b").unwrap().as_deref(), Some("2"));
}

#[test]
fn si_escribir_falla_no_queda_ningun_cambio_ni_en_memoria_ni_en_disco() {
    let (archivo, clave) = prueba("falla");
    let mut base = Base::abrir(archivo.clone(), clave, fijo(INSTALACION)).unwrap();
    let antes = fs::read(&archivo).unwrap();

    let resultado = base.escribir(|tx| {
        tx.execute("INSERT INTO ajustes VALUES (?, ?)", ["a", "1"])?;
        tx.execute("INSERT INTO tabla_que_no_existe VALUES (1)", [])
    });

    assert!(matches!(resultado, Err(ErrorDeBase::Sqlite(_))));
    assert_eq!(base.ajuste("a").unwrap(), None);
    assert_eq!(fs::read(&archivo).unwrap(), antes);
}

#[test]
fn sigue_funcionando_despues_de_un_fallo() {
    let (archivo, clave) = prueba("despues-del-fallo");
    let mut base = Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap();
    let _ = base.escribir(|tx| tx.execute("INSERT INTO tabla_que_no_existe VALUES (1)", []));

    anotar(&mut base, "a", "1");

    assert_eq!(base.ajuste("a").unwrap().as_deref(), Some("1"));
}

#[test]
fn mantiene_las_claves_foraneas_activas_despues_de_guardar() {
    let (archivo, clave) = prueba("foraneas");
    let mut base = Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap();

    anotar(&mut base, "a", "1");

    let activas: i64 = base.conexion().query_row("PRAGMA foreign_keys", [], |fila| fila.get(0)).unwrap();
    assert_eq!(activas, 1);
}

#[test]
fn borrar_todo_deja_una_base_vacia_con_una_fecha_de_instalacion_nueva_tambien_en_disco() {
    let (archivo, clave) = prueba("borrar");
    let ahora = Arc::new(Mutex::new(INSTALACION));
    let reloj_compartido = ahora.clone();
    let reloj: Reloj = Arc::new(move || momento(*reloj_compartido.lock().unwrap()));
    let mut base = Base::abrir(archivo.clone(), clave, reloj).unwrap();
    anotar(&mut base, "nota", "vieja");

    *ahora.lock().unwrap() = "2026-11-01T08:00:00.000Z";
    base.borrar_todo().unwrap();

    assert_eq!(base.ajuste("nota").unwrap(), None);
    assert_eq!(base.ajuste(INSTALADA_EL).unwrap().as_deref(), Some("2026-11-01T08:00:00.000Z"));
    let reabierta = Base::abrir(archivo, clave, fijo(INSTALACION)).unwrap();
    assert_eq!(reabierta.ajuste("nota").unwrap(), None);
}

fn apartados(carpeta: &Path) -> Vec<PathBuf> {
    fs::read_dir(carpeta)
        .unwrap()
        .map(|entrada| entrada.unwrap().path())
        .filter(|ruta| ruta.to_string_lossy().contains(".ilegible-"))
        .collect()
}

fn archivos(carpeta: &Path) -> Vec<String> {
    let mut nombres: Vec<String> = fs::read_dir(carpeta).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    nombres.sort();
    nombres
}

#[test]
fn la_primera_vez_crea_la_clave_protegida_y_el_archivo_encriptado() {
    let carpeta = carpeta("primera-vez");

    abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap();

    let clave = ArchivoProtegido::new(carpeta.join("clave-datos.bin")).leer().unwrap();
    assert_eq!(clave_de_la_base(&clave).map(|c| c.len()), Some(32));
    assert_eq!(&fs::read(carpeta.join("datos.db")).unwrap()[..4], b"NUDB");
    assert_eq!(archivos(&carpeta), ["clave-datos.bin", "datos.db"]);
}

#[test]
fn al_reabrir_usa_la_misma_clave_y_recupera_los_datos() {
    let carpeta = carpeta("misma-clave");
    let mut primera = abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap();
    anotar(&mut primera, "nota", "sigue acá");
    drop(primera);
    let clave = fs::read(carpeta.join("clave-datos.bin")).unwrap();

    let segunda = abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap();

    assert_eq!(fs::read(carpeta.join("clave-datos.bin")).unwrap(), clave);
    assert_eq!(segunda.ajuste("nota").unwrap().as_deref(), Some("sigue acá"));
}

#[test]
fn si_se_perdio_la_clave_aparta_la_base_vieja_sin_borrarla_y_empieza_una_nueva() {
    let carpeta = carpeta("sin-clave");
    let mut primera = abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap();
    anotar(&mut primera, "nota", "vieja");
    drop(primera);
    let vieja = fs::read(carpeta.join("datos.db")).unwrap();
    fs::remove_file(carpeta.join("clave-datos.bin")).unwrap();

    let segunda = abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap();

    assert_eq!(segunda.ajuste("nota").unwrap(), None);
    let apartados = apartados(&carpeta);
    assert_eq!(apartados.len(), 1);
    assert_eq!(fs::read(&apartados[0]).unwrap(), vieja);
}

#[test]
fn si_el_archivo_esta_danado_lo_aparta_y_empieza_una_base_nueva() {
    let carpeta = carpeta("danada");
    drop(abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap());
    fs::write(carpeta.join("datos.db"), "esto no es la base de datos").unwrap();

    let segunda = abrir_la_base(&carpeta, fijo(INSTALACION)).unwrap();

    assert!(segunda.ajuste(INSTALADA_EL).unwrap().is_some());
    assert_eq!(apartados(&carpeta).len(), 1);
}

#[test]
fn la_base_sellada_se_abre_igual_que_la_de_electron_y_cada_guardado_sale_distinto() {
    let clave = clave_nueva();
    let primera = sellar_base(&clave, b"SQLite format 3");
    let segunda = sellar_base(&clave, b"SQLite format 3");

    assert_ne!(primera, segunda);
    assert_eq!(abrir_base(&clave, &primera).as_deref(), Some(&b"SQLite format 3"[..]));
    assert_eq!(abrir_base(&clave_nueva(), &primera), None);
}
