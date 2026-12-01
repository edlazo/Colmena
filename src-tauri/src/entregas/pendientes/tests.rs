//! Los casos de `tests/entregas-pendientes.test.ts`.

use std::fs;

use chrono::{DateTime, Local};

use super::*;
use crate::avisos::{Avisador, Mostrado, Tipo};
use crate::cifrado::clave_nueva;

struct Prueba {
    base: Arc<Mutex<Base>>,
    ahora: Arc<Mutex<DateTime<Local>>>,
    pendientes: EntregasPendientes,
}

fn hora(texto: &str) -> DateTime<Local> {
    DateTime::parse_from_rfc3339(texto).unwrap().with_timezone(&Local)
}

const ENVIADA: &str = "2026-10-17T13:05:00.000Z";

fn pendiente() -> EntregaSinConfirmar {
    EntregaSinConfirmar {
        comision_id: "1001".into(),
        practica_id: "90001".into(),
        archivo: "tp.pdf".into(),
        entregas_antes: 1,
        enviada_el: ENVIADA.into(),
    }
}

fn registrada(fecha: &str, numero: i64) -> EntregaHecha {
    EntregaHecha { comision_id: "1001".into(), practica_id: "90001".into(), fecha: fecha.into(), numero: Some(numero) }
}

impl Prueba {
    fn sql(&self, consulta: &str) {
        self.base.lock().unwrap().escribir(|tx| tx.execute_batch(consulta)).unwrap();
    }

    /// Una entrega del historial guardado de la práctica 90001, vista ahora si no se dice otra cosa.
    fn entrega(&self, numero: i64, fecha: &str, archivo: Option<&str>, visto_el: Option<&str>) {
        let visto_el = visto_el.map_or_else(|| iso(self.ahora.lock().unwrap().fixed_offset()), str::to_string);
        self.base
            .lock()
            .unwrap()
            .escribir(|tx| {
                tx.execute(
                    "INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, visto_el)
                     VALUES ('1001', '90001', 'entrega', ?, ?, ?, ?)",
                    rusqlite::params![fecha, numero, archivo, visto_el],
                )
            })
            .unwrap();
    }

    fn comisiones(&self) -> Vec<String> {
        self.pendientes.comisiones().unwrap()
    }

    fn comprobar(&self) -> Vec<EntregaHecha> {
        self.pendientes.comprobar().unwrap()
    }
}

fn prueba(nombre: &str) -> Prueba {
    let carpeta = std::env::temp_dir().join(format!("colmena-pendientes-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let ahora = Arc::new(Mutex::new(hora("2026-10-17T13:30:00.000Z")));
    let reloj_de_la_base = ahora.clone();
    let base = Base::abrir(carpeta.join("datos.db"), clave_nueva(), Arc::new(move || reloj_de_la_base.lock().unwrap().fixed_offset())).unwrap();
    let base = Arc::new(Mutex::new(base));
    let reloj = ahora.clone();
    let pendientes = EntregasPendientes::new(base.clone(), Arc::new(move || *reloj.lock().unwrap()));
    let p = Prueba { base, ahora, pendientes };
    p.sql(
        "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida, practicas_leidas_el)
         VALUES ('1001', 'Matemática Discreta', '3621', '01', 'Alumno/a', 0, 1, '2026-10-17T12:00:00.000Z'),
                ('1002', 'Análisis Matemático I', '3622', '01', 'Alumno/a', 1, 1, '2026-10-17T12:00:00.000Z');
         INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, previo, visto_el, cambio_el)
         VALUES ('1001', '90001', 'Guía 2', 'Unidad 1', 'Obligatoria', 0, '2026-10-01T10:00:00.000Z', '2026-10-01T10:00:00.000Z');",
    );
    p.entrega(1, "2026-10-03T21:05:40", Some("v1.pdf"), Some("2026-10-04T10:00:00.000Z"));
    p
}

#[test]
fn la_vuelta_siguiente_lee_la_lista_de_practicas_de_su_comision_una_sola_vez() {
    let p = prueba("lista");
    assert!(p.comisiones().is_empty());
    p.pendientes.anotar(&pendiente()).unwrap();
    assert_eq!(p.comisiones(), ["1001"]);

    // Una vuelta leyó la lista después de que salió: de ahí en adelante, la sigue la revisión completa.
    p.sql("UPDATE comisiones SET practicas_leidas_el = '2026-10-17T13:10:00.000Z' WHERE id = '1001'");
    assert!(p.comisiones().is_empty());
}

#[test]
fn cuando_aparece_en_el_historial_con_el_mismo_archivo_la_devuelve_una_sola_vez() {
    let p = prueba("aparece");
    p.pendientes.anotar(&pendiente()).unwrap();
    assert!(p.comprobar().is_empty());

    p.entrega(2, "2026-10-17T10:05:12", Some("tp.pdf"), None);
    assert_eq!(p.comprobar(), [registrada("2026-10-17T10:05:12", 2)]);
    assert!(p.comprobar().is_empty());
    assert!(p.comisiones().is_empty());
}

#[test]
fn al_confirmarla_en_el_momento_se_borra_y_no_se_sigue_buscando() {
    let p = prueba("confirmada");
    p.pendientes.anotar(&pendiente()).unwrap();
    p.pendientes.olvidar(&pendiente()).unwrap();
    p.entrega(2, "2026-10-17T10:05:12", Some("tp.pdf"), None);
    assert!(p.comisiones().is_empty());
    assert!(p.comprobar().is_empty());
}

#[test]
fn la_encuentra_aunque_miel_muestre_el_nombre_con_otras_mayusculas() {
    let p = prueba("mayusculas");
    p.pendientes.anotar(&pendiente()).unwrap();
    p.entrega(2, "2026-10-17T10:05:12", Some("TP.PDF"), None);
    assert_eq!(p.comprobar(), [registrada("2026-10-17T10:05:12", 2)]);
}

#[test]
fn la_entrega_de_mas_de_un_companero_con_otro_archivo_no_es_la_suya_y_la_sigue_buscando() {
    let p = prueba("companero");
    p.pendientes.anotar(&pendiente()).unwrap();
    p.entrega(2, "2026-10-17T10:04:00", Some("de-un-companero.pdf"), None);
    assert!(p.comprobar().is_empty());

    p.entrega(3, "2026-10-17T10:05:12", Some("tp.pdf"), None);
    assert_eq!(p.comprobar(), [registrada("2026-10-17T10:05:12", 3)]);
}

#[test]
fn una_entrega_que_ya_estaba_antes_de_enviar_no_cuenta_aunque_sea_del_mismo_archivo() {
    let p = prueba("vieja");
    p.pendientes.anotar(&EntregaSinConfirmar { archivo: "v1.pdf".into(), ..pendiente() }).unwrap();
    assert!(p.comprobar().is_empty());

    // Ni una guardada antes de enviar, aunque el historial tenga más entregas de las que mostraba MIeL.
    let sin_antes = EntregaSinConfirmar { archivo: "v1.pdf".into(), entregas_antes: 0, enviada_el: "2026-10-17T13:06:00.000Z".into(), ..pendiente() };
    p.pendientes.anotar(&sin_antes).unwrap();
    assert!(p.comprobar().is_empty());
}

#[test]
fn pasados_los_dias_de_busqueda_sin_aparecer_se_deja_de_buscar() {
    let p = prueba("dias");
    p.pendientes.anotar(&pendiente()).unwrap();
    let enviada = hora(ENVIADA);
    *p.ahora.lock().unwrap() = enviada + TimeDelta::days(DIAS_DE_BUSQUEDA) - TimeDelta::minutes(1);
    p.comprobar();
    assert_eq!(p.comisiones(), ["1001"]);

    *p.ahora.lock().unwrap() = enviada + TimeDelta::days(DIAS_DE_BUSQUEDA) + TimeDelta::minutes(1);
    assert!(p.comprobar().is_empty());
    assert!(p.comisiones().is_empty());
    // Si aparece después, ya no se avisa: la persona la revisó en MIeL.
    p.entrega(2, "2026-10-20T10:05:12", Some("tp.pdf"), None);
    assert!(p.comprobar().is_empty());
}

#[test]
fn al_aparecer_sale_el_aviso_entrega_registrada_con_el_numero_de_entrega() {
    let p = prueba("aviso");
    let mostrados = Arc::new(Mutex::new(vec![]));
    let anotados = mostrados.clone();
    let ahora = p.ahora.clone();
    let avisador = Avisador::new(p.base.clone(), Box::new(move |m| anotados.lock().unwrap().push(m)), Arc::new(move || *ahora.lock().unwrap()));
    p.pendientes.anotar(&pendiente()).unwrap();
    p.entrega(2, "2026-10-17T10:05:12", Some("tp.pdf"), None);

    for hecha in p.comprobar() {
        avisador.entrega_registrada(&hecha).unwrap();
    }

    let esperado = Mostrado {
        tipo: Tipo::Registrada,
        titulo: "Entrega registrada".into(),
        cuerpo: "Guía 2, como 2.ª entrega. Matemática Discreta.".into(),
        enlace: Some("/portafolio/entregas/comision/1001/id/90001".into()),
        resumen: false,
    };
    assert_eq!(*mostrados.lock().unwrap(), [esperado]);
}

#[test]
fn si_la_comision_ya_no_esta_en_miel_se_borra_con_ella() {
    let p = prueba("sin-comision");
    p.pendientes.anotar(&pendiente()).unwrap();
    p.sql("DELETE FROM comisiones WHERE id = '1001'");
    assert!(p.comisiones().is_empty());
    assert!(p.comprobar().is_empty());
}
