//! El escenario de `fixtures/espejo/guardado/escenario.json`, comparado con lo que hace la app de Electron
//! (ver `tests/guardado-espejo.test.ts`), y algunos casos sueltos.

use std::fs;

use rusqlite::types::ValueRef;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::*;
use crate::cifrado::clave_nueva;

const TABLAS: [&str; 9] =
    ["ajustes", "comisiones", "mensajes", "foro_temas", "foro_publicaciones", "practicas", "practica_historial", "eventos", "material"];

/// Un guardado sobre una base nueva, con un reloj que el test mueve a mano.
fn guardado(nombre: &str, inicio: &str) -> (Guardado, Arc<Mutex<Base>>, Arc<Mutex<DateTime<FixedOffset>>>) {
    let carpeta = std::env::temp_dir().join(format!("colmena-guardado-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let ahora = Arc::new(Mutex::new(DateTime::parse_from_rfc3339(inicio).unwrap()));
    let compartido = ahora.clone();
    let reloj: Reloj = Arc::new(move || *compartido.lock().unwrap());
    let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), reloj.clone()).unwrap()));
    (Guardado::new(base.clone(), reloj), base, ahora)
}

fn arg<T: DeserializeOwned>(args: &[Value], i: usize) -> T {
    serde_json::from_value(args[i].clone()).unwrap()
}

/// Corre un paso del escenario con el nombre del método de `MielStore` y devuelve lo mismo que devuelve él.
fn correr(g: &Guardado, ahora: &Arc<Mutex<DateTime<FixedOffset>>>, paso: &str, args: &[Value]) -> Value {
    let id = |i: usize| arg::<String>(args, i);
    let pendientes = |i: usize| (arg::<i64>(args, i), arg::<Vec<String>>(args, i + 1), arg::<bool>(args, i + 2));
    match paso {
        "avanzar" => {
            *ahora.lock().unwrap() += Duration::minutes(arg(args, 0));
            Value::Null
        }
        "saveComisiones" => json!(g.guardar_comisiones(&arg::<Vec<Comision>>(args, 0), arg::<Option<String>>(args, 1).as_deref()).unwrap()),
        "saveInbox" => json!(g.guardar_bandeja(&id(0), &arg::<Vec<MensajeResumen>>(args, 1), arg(args, 2)).unwrap()),
        "saveTopics" => json!(g.guardar_temas(&id(0), &arg::<Vec<TemaForo>>(args, 1), arg(args, 2)).unwrap()),
        "savePracticas" => json!(g.guardar_practicas(&id(0), &arg::<Vec<Practica>>(args, 1)).unwrap()),
        "saveMaterial" => json!(g.guardar_material(&id(0), &arg::<Vec<CarpetaMaterial>>(args, 1)).unwrap()),
        "saveEvents" => json!(g.guardar_eventos(&arg::<Vec<Evento>>(args, 0)).unwrap()),
        "saveMessage" => json!(g.guardar_mensaje(&id(0), &arg::<MensajeCompleto>(args, 1)).unwrap()),
        "saveTopicPosts" => json!(g.guardar_publicaciones(&id(0), &id(1), &arg::<Vec<PublicacionForo>>(args, 2)).unwrap()),
        "savePractica" => json!(g.guardar_practica(&id(0), &id(1), &arg::<Vec<PasoHistorial>>(args, 2)).unwrap()),
        "pendingMessages" => {
            let (limite, saltear, previo) = pendientes(1);
            json!(g.mensajes_pendientes(&id(0), limite, &saltear, previo).unwrap())
        }
        "pendingTopics" => {
            let (limite, saltear, previo) = pendientes(1);
            json!(g.temas_pendientes(&id(0), limite, &saltear, previo).unwrap())
        }
        "pendingPracticas" => {
            let (limite, saltear, previo) = pendientes(1);
            json!(g.practicas_pendientes(&id(0), limite, &saltear, previo).unwrap())
        }
        "lastFullCheckAt" => json!(g.ultima_revision_completa().map(iso)),
        "recordFullCheck" => {
            g.anotar_revision_completa(*ahora.lock().unwrap()).unwrap();
            Value::Null
        }
        "comisiones" => json!(g.comisiones().unwrap()),
        otro => panic!("paso desconocido: {otro}"),
    }
}

/// Cada tabla con sus columnas y sus filas en el orden en que se guardaron.
fn tablas(base: &Base) -> Value {
    let mut tablas = serde_json::Map::new();
    for tabla in TABLAS {
        let mut consulta = base.conexion().prepare(&format!("SELECT * FROM {tabla} ORDER BY rowid")).unwrap();
        let columnas: Vec<String> = consulta.column_names().into_iter().map(str::to_string).collect();
        let filas: Vec<Value> = consulta
            .query_map([], |fila| {
                (0..columnas.len())
                    .map(|i| {
                        Ok(match fila.get_ref(i)? {
                            ValueRef::Null => Value::Null,
                            ValueRef::Integer(n) => json!(n),
                            ValueRef::Real(n) => json!(n),
                            ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                            ValueRef::Blob(_) => panic!("blob en {tabla}"),
                        })
                    })
                    .collect::<rusqlite::Result<Vec<Value>>>()
                    .map(Value::Array)
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        // Una tabla vacía no muestra sus columnas, como en el test de TypeScript.
        let columnas = if filas.is_empty() { vec![] } else { columnas };
        tablas.insert(tabla.to_string(), json!({ "columnas": columnas, "filas": filas }));
    }
    Value::Object(tablas)
}

#[test]
fn guarda_el_escenario_igual_que_electron() {
    let escenario: Value = serde_json::from_str(include_str!("../../../fixtures/espejo/guardado/escenario.json")).unwrap();
    let electron: Value = serde_json::from_str(include_str!("../../../fixtures/espejo/guardado/resultado.json")).unwrap();
    let (g, base, ahora) = guardado("escenario", escenario["inicio"].as_str().unwrap());

    let mut resultados = vec![];
    for paso in escenario["pasos"].as_array().unwrap() {
        let paso = paso.as_array().unwrap();
        resultados.push(correr(&g, &ahora, paso[0].as_str().unwrap(), &paso[1..]));
    }

    assert_eq!(resultados.len(), electron["resultados"].as_array().unwrap().len());
    for (i, (rust, ts)) in resultados.iter().zip(electron["resultados"].as_array().unwrap()).enumerate() {
        assert_eq!(rust, ts, "paso {i}: {}", escenario["pasos"][i][0]);
    }
    let tablas = tablas(&base.lock().unwrap());
    for tabla in TABLAS {
        assert_eq!(tablas[tabla], electron["tablas"][tabla], "tabla {tabla}");
    }
}

#[test]
fn guardar_una_seccion_de_una_comision_que_no_esta_es_un_error() {
    let (g, _, _) = guardado("sin-comision", "2026-10-14T13:00:00.000Z");
    let resultado = g.guardar_bandeja("1001", &[], 0);
    assert!(resultado.unwrap_err().to_string().contains("La comisión 1001 no está guardada"));
}

#[test]
fn una_fecha_ilegible_de_la_ultima_revision_completa_es_como_no_haberla_hecho() {
    let (g, base, _) = guardado("revision-ilegible", "2026-10-14T13:00:00.000Z");
    base.lock().unwrap().escribir(|tx| tx.execute("INSERT INTO ajustes VALUES (?, 'ayer')", [ULTIMA_REVISION_COMPLETA])).unwrap();

    assert_eq!(g.ultima_revision_completa(), None);
}

#[test]
fn sin_limite_no_hay_pendientes() {
    let (g, _, _) = guardado("sin-limite", "2026-10-14T13:00:00.000Z");
    assert_eq!(g.mensajes_pendientes("1001", 0, &[], false).unwrap(), Vec::<String>::new());
}
