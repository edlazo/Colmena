//! Los casos de `tests/notifications.test.ts`.

use std::fs;

use chrono::TimeZone;

use super::*;
use crate::cifrado::clave_nueva;

fn a_las(dia: u32, hora: u32, minuto: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, dia, hora, minuto, 0).unwrap()
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    ahora: Arc<Mutex<DateTime<Local>>>,
    mostrados: Arc<Mutex<Vec<Mostrado>>>,
    cambios: Arc<Mutex<u32>>,
    avisador: Avisador,
}

fn prueba(nombre: &str) -> Prueba {
    let carpeta = std::env::temp_dir().join(format!("colmena-avisos-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let ahora = Arc::new(Mutex::new(a_las(14, 8, 0)));
    let reloj_compartido = ahora.clone();
    let reloj: RelojLocal = Arc::new(move || *reloj_compartido.lock().unwrap());
    let reloj_de_la_base = reloj.clone();
    let base = Base::abrir(carpeta.join("datos.db"), clave_nueva(), Arc::new(move || reloj_de_la_base().fixed_offset())).unwrap();
    let base = Arc::new(Mutex::new(base));
    let mostrados = Arc::new(Mutex::new(vec![]));
    let anotados = mostrados.clone();
    let mut avisador = Avisador::new(base.clone(), Box::new(move |m| anotados.lock().unwrap().push(m)), reloj);
    let cambios = Arc::new(Mutex::new(0));
    let contados = cambios.clone();
    avisador.al_cambiar(move || *contados.lock().unwrap() += 1);
    let p = Prueba { base, ahora, mostrados, cambios, avisador };
    p.sql(
        "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida)
         VALUES ('1001', 'Matemática Discreta', '3621', '01', 'Alumno/a', 0, 1), ('1002', 'Análisis Matemático I', '3622', '01', 'Alumno/a', 1, 1)",
        &[],
    );
    // La primera vez anota desde cuándo avisar: lo anterior no se avisa.
    p.avisador.despues_de_la_vuelta().unwrap();
    p.ir_a(a_las(14, 9, 0));
    p
}

impl Prueba {
    fn sql(&self, consulta: &str, valores: &[&dyn rusqlite::ToSql]) {
        self.base.lock().unwrap().escribir(|tx| tx.execute(consulta, valores)).unwrap();
    }

    fn ir_a(&self, momento: DateTime<Local>) {
        *self.ahora.lock().unwrap() = momento;
    }

    fn recordatorio(&self, id: i64, titulo: &str, vence: &str, estado: &str, propuesta: Option<&str>) {
        self.sql(
            "INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, propuesta_vence, creado_el, cambio_el)
             VALUES (?, 'miel', ?, ?, ?, '1001', NULL, ?, '2026-10-14T09:00', '2026-10-14T09:00')",
            &[&id, &estado, &titulo, &vence, &propuesta],
        );
    }

    fn mensaje(&self, id: &str, visto_el: DateTime<Local>, rol: Option<&str>, comision: &str) {
        self.sql(
            "INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol)
             VALUES (?, ?, '2026-10-14T09:00:00', 'Ferreyra, Diego', ?, 0, 0, 0, 0, ?, ?)",
            &[&id, &comision, &format!("Asunto {id}"), &iso(visto_el.fixed_offset()), &rol],
        );
    }

    fn mostrados(&self) -> Vec<Mostrado> {
        self.mostrados.lock().unwrap().clone()
    }

    fn titulos(&self) -> Vec<String> {
        self.mostrados().into_iter().map(|m| m.titulo).collect()
    }

    fn contar(&self, donde: &str) -> i64 {
        let consulta = format!("SELECT COUNT(*) FROM notificaciones WHERE {donde}");
        self.base.lock().unwrap().conexion().query_row(&consulta, [], |f| f.get(0)).unwrap()
    }
}

fn mostrado(tipo: Tipo, titulo: &str, cuerpo: &str, enlace: Option<&str>) -> Mostrado {
    Mostrado { tipo, titulo: titulo.into(), cuerpo: cuerpo.into(), enlace: enlace.map(str::to_string), resumen: false }
}

#[test]
fn avisa_un_mensaje_de_un_docente_una_sola_vez() {
    let p = prueba("mensaje");
    p.mensaje("70002", a_las(14, 9, 0), Some("Tutor/a"), "1001");

    p.avisador.despues_de_la_vuelta().unwrap();
    p.avisador.despues_de_la_vuelta().unwrap();

    let enlace = "/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002";
    assert_eq!(p.mostrados(), [mostrado(Tipo::Docente, "Ferreyra, Diego, Tutor/a", "Asunto 70002. Matemática Discreta.", Some(enlace))]);
    assert_eq!(p.contar("1 = 1"), 1);
}

#[test]
fn no_avisa_lo_que_la_app_vio_antes_de_empezar_a_avisar() {
    let p = prueba("antes");
    p.mensaje("70001", a_las(14, 7, 0), Some("Tutor/a"), "1001");

    p.avisador.despues_de_la_vuelta().unwrap();

    assert!(p.mostrados().is_empty());
}

#[test]
fn no_avisa_mensajes_de_alumnos() {
    let p = prueba("alumnos");
    p.mensaje("70003", a_las(14, 9, 0), Some("Alumno/a"), "1001");

    p.avisador.despues_de_la_vuelta().unwrap();

    assert!(p.mostrados().is_empty());
}

#[test]
fn con_mas_de_3_novedades_sale_un_solo_aviso_aunque_el_historial_las_guarde_todas() {
    let p = prueba("resumen");
    for id in ["1", "2", "3"] {
        p.mensaje(id, a_las(14, 9, 0), Some("Tutor/a"), "1001");
    }
    p.mensaje("4", a_las(14, 9, 0), Some("Tutor/a"), "1002");

    p.avisador.despues_de_la_vuelta().unwrap();

    let resumen = Mostrado { tipo: Tipo::Docente, titulo: "4 novedades en 2 materias".into(), cuerpo: "Abrí Colmena para verlas.".into(), enlace: None, resumen: true };
    assert_eq!(p.mostrados(), [resumen]);
    assert_eq!(p.contar("1 = 1"), 4);
    assert_eq!(p.contar("leida_el IS NULL"), 4);
}

#[test]
fn avisa_una_fecha_detectada_para_verificar_y_una_posible_prorroga() {
    let p = prueba("detectadas");
    p.recordatorio(1, "TP2", "2026-10-15T23:30", "por_verificar", None);
    p.recordatorio(2, "CAJA BLANCA", "2026-10-16T23:59", "confirmado", Some("2026-10-21T23:59"));

    p.avisador.despues_de_la_vuelta().unwrap();

    let avisos: Vec<(Tipo, String)> = p.mostrados().into_iter().map(|m| (m.tipo, m.titulo)).collect();
    assert_eq!(avisos, [(Tipo::Recordatorio, "TP2 cierra el 15/10 23:30".into()), (Tipo::Prorroga, "CAJA BLANCA: 16/10 → 21/10".into())]);
}

#[test]
fn avisa_a_los_3_dias_a_1_dia_y_a_las_3_horas_una_vez_cada_uno() {
    let p = prueba("entregas");
    p.recordatorio(1, "TPO N°2", "2026-10-17T23:30", "confirmado", None);

    p.ir_a(a_las(14, 23, 31));
    p.avisador.cada_minuto().unwrap();
    p.avisador.cada_minuto().unwrap();
    p.ir_a(a_las(16, 23, 31));
    p.avisador.cada_minuto().unwrap();
    p.ir_a(a_las(17, 20, 31));
    p.avisador.cada_minuto().unwrap();

    assert_eq!(p.titulos(), ["Faltan 3 días: TPO N°2", "Mañana cierra TPO N°2", "Quedan 2 horas: TPO N°2"]);
    assert!(p.mostrados()[0].cuerpo.ends_with("Cierra el sábado 17/10 a las 23:30."), "{}", p.mostrados()[0].cuerpo);
}

#[test]
fn si_la_app_estuvo_cerrada_solo_avisa_el_mas_urgente() {
    let p = prueba("mas-urgente");
    p.recordatorio(1, "TPO N°2", "2026-10-14T11:30", "confirmado", None);

    p.avisador.cada_minuto().unwrap();

    assert_eq!(p.titulos(), ["Quedan 2 horas: TPO N°2"]);
}

#[test]
fn no_avisa_lo_que_no_esta_confirmado_ni_lo_que_ya_paso() {
    let p = prueba("no-confirmado");
    p.recordatorio(1, "Por verificar", "2026-10-14T11:30", "por_verificar", None);
    p.recordatorio(2, "Entregado", "2026-10-14T11:30", "entregado", None);
    p.recordatorio(3, "Pasado", "2026-10-14T08:30", "confirmado", None);

    p.avisador.cada_minuto().unwrap();

    assert!(p.mostrados().is_empty());
}

#[test]
fn si_la_entrega_cambia_de_fecha_avisa_de_nuevo_para_la_fecha_nueva() {
    let p = prueba("cambia-fecha");
    p.recordatorio(1, "CAJA BLANCA", "2026-10-14T11:00", "confirmado", None);
    p.avisador.cada_minuto().unwrap();
    p.sql("UPDATE recordatorios SET vence = '2026-10-15T08:00' WHERE id = 1", &[]);

    p.ir_a(a_las(15, 6, 0));
    p.avisador.cada_minuto().unwrap();

    assert_eq!(p.titulos(), ["Quedan 2 horas: CAJA BLANCA", "Quedan 2 horas: CAJA BLANCA"]);
}

#[test]
fn el_freno_de_emergencia_se_avisa_y_queda_en_el_historial() {
    let p = prueba("freno");
    let motivo = "MIeL respondió 503 (servicio no disponible).";
    let desde = iso(a_las(14, 9, 0).fixed_offset());

    p.avisador.freno_activado(motivo, &desde).unwrap();
    p.avisador.freno_activado(motivo, &desde).unwrap();

    assert_eq!(p.mostrados(), [mostrado(Tipo::Freno, "Sincronización detenida", motivo, None)]);
    assert_eq!(*p.cambios.lock().unwrap(), 1);
}

#[test]
fn avisa_una_sola_vez_que_una_entrega_quedo_registrada_en_miel() {
    let p = prueba("registrada");
    p.sql(
        "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, previo, visto_el, cambio_el)
         VALUES ('1001', '90001', 'Guía de ejercicios N2', '', 'Obligatoria', 0, '2026-10-14T08:00:00Z', '2026-10-14T08:00:00Z')",
        &[],
    );
    let entrega = || EntregaHecha { comision_id: "1001".into(), practica_id: "90001".into(), fecha: "2026-10-14T09:05:12".into(), numero: Some(2) };

    p.avisador.entrega_registrada(&entrega()).unwrap();
    p.avisador.entrega_registrada(&entrega()).unwrap();
    p.avisador.entrega_registrada(&EntregaHecha { practica_id: "99999".into(), numero: None, ..entrega() }).unwrap();

    assert_eq!(
        p.mostrados(),
        [
            mostrado(
                Tipo::Registrada,
                "Entrega registrada",
                "Guía de ejercicios N2, como 2.ª entrega. Matemática Discreta.",
                Some("/portafolio/entregas/comision/1001/id/90001"),
            ),
            mostrado(Tipo::Registrada, "Entrega registrada", "Matemática Discreta.", Some("/portafolio/entregas/comision/1001/id/99999")),
        ]
    );
}

#[test]
fn marcar_todo_como_leido_deja_el_contador_en_cero() {
    let p = prueba("leido");
    p.mensaje("70002", a_las(14, 9, 0), Some("Tutor/a"), "1001");
    p.avisador.despues_de_la_vuelta().unwrap();
    assert_eq!(p.contar("leida_el IS NULL"), 1);

    marcar_todo_leido(&mut p.base.lock().unwrap(), a_las(14, 9, 30)).unwrap();

    assert_eq!(p.contar("leida_el IS NULL"), 0);
}

/// Un archivo del material; `bajado` deja en la PC la misma versión que muestra MIeL.
fn archivo(p: &Prueba, comision: &str, id: &str, bajado: bool, tipo: &str) {
    let bajado_de = bajado.then_some("2026-08-10|1024");
    p.sql(
        "INSERT INTO material (comision_id, id, carpeta, seccion, orden, tipo, nombre, lectura, subida, bytes, url, visto_el, bajado_de)
         VALUES (?, ?, 'Unidad 1', 'Clase 1', 0, ?, 'Apunte', 'Obligatoria', '2026-08-10', 1024, '/x', '2026-10-14T08:00:00Z', ?)",
        &[&comision, &id, &tipo, &bajado_de],
    );
}

#[test]
fn el_material_cargado_se_avisa_una_vez_por_materia_sin_contar_links_ni_videos() {
    let p = prueba("material");
    p.sql("UPDATE comisiones SET material_bajado_el = '2026-10-14T09:00:00.000Z'", &[]);
    archivo(&p, "1001", "1", true, "archivo");
    archivo(&p, "1001", "2", true, "archivo");
    archivo(&p, "1001", "3", false, "link");

    p.avisador.material_cargado(&["1001".into()]).unwrap();
    p.avisador.material_cargado(&["1001".into()]).unwrap();

    assert_eq!(p.mostrados(), [mostrado(Tipo::Material, "Material cargado", "Matemática Discreta: 2 archivos.", None)]);
    assert_eq!(p.contar("tipo = 'material' AND titulo = 'Material cargado'"), 1);
}

#[test]
fn dice_cuantos_archivos_no_se_pudieron_bajar_y_una_materia_sin_archivos_no_avisa() {
    let p = prueba("material-faltan");
    p.sql("UPDATE comisiones SET material_bajado_el = '2026-10-14T09:00:00.000Z'", &[]);
    archivo(&p, "1001", "1", true, "archivo");
    archivo(&p, "1001", "2", false, "archivo");

    p.avisador.material_cargado(&["1001".into(), "1002".into()]).unwrap();

    let cuerpos: Vec<String> = p.mostrados().into_iter().map(|m| m.cuerpo).collect();
    assert_eq!(cuerpos, ["Matemática Discreta: 1 de 2 archivos. Uno no se pudo bajar: se reintenta solo."]);
}

#[test]
fn arma_el_texto_del_material_en_singular_y_en_plural() {
    assert_eq!(texto_del_material("Física", 1, 1), "Física: 1 archivo.");
    assert_eq!(texto_del_material("Física", 3, 5), "Física: 3 de 5 archivos. 2 no se pudieron bajar: se reintenta solo.");
}

#[test]
fn el_aviso_le_llega_a_la_ventana_como_toast() {
    let json = serde_json::to_value(mostrado(Tipo::Prorroga, "T", "C", None)).unwrap();
    assert_eq!(json, serde_json::json!({ "tipo": "prorroga", "titulo": "T", "cuerpo": "C", "enlace": null, "resumen": false }));
}
