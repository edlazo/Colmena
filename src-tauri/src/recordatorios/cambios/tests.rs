//! Los casos de `tests/reminders.test.ts`.

use std::fs;

use chrono::{DateTime, Local, TimeZone};
use rusqlite::ToSql;

use super::*;
use crate::cifrado::clave_nueva;

fn a_las(dia: u32, hora: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, dia, hora, 0, 0).unwrap()
}

#[derive(Debug, PartialEq)]
struct Fila {
    id: i64,
    origen: String,
    estado: String,
    titulo: String,
    vence: String,
    propuesta_vence: Option<String>,
}

struct Prueba {
    base: Arc<Mutex<Base>>,
    ahora: Arc<Mutex<DateTime<Local>>>,
    recordatorios: Recordatorios,
}

fn prueba(nombre: &str) -> Prueba {
    let carpeta = std::env::temp_dir().join(format!("colmena-recordatorios-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&carpeta);
    let ahora = Arc::new(Mutex::new(a_las(5, 12)));
    let compartido = ahora.clone();
    let reloj: RelojLocal = Arc::new(move || *compartido.lock().unwrap());
    let de_la_base = reloj.clone();
    let base = Base::abrir(carpeta.join("datos.db"), clave_nueva(), Arc::new(move || de_la_base().fixed_offset())).unwrap();
    let base = Arc::new(Mutex::new(base));
    let p = Prueba { recordatorios: Recordatorios::new(base.clone(), reloj), base, ahora };
    p.sql("INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1)", &[]);
    p.sql(
        "INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el)
         VALUES ('80001', '1001', 'Consultas', '', 1, 1, 1, NULL, 0, 0, '2026-10-01', '2026-10-01')",
        &[],
    );
    p
}

impl Prueba {
    fn sql(&self, consulta: &str, valores: &[&dyn ToSql]) {
        self.base.lock().unwrap().escribir(|tx| tx.execute(consulta, valores)).unwrap();
    }

    fn mensaje(&self, id: &str, texto: Option<&str>) {
        self.mensaje_de(id, texto, "Tutor/a");
    }

    fn mensaje_de(&self, id: &str, texto: Option<&str>, rol: &str) {
        let fecha = "2026-10-01T10:00:00";
        self.sql(
            "INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto)
             VALUES (?, '1001', ?, 'Docente, Ana', ?, 1, 0, 0, 0, ?, ?, ?)",
            &[&id, &fecha, &format!("Asunto {id}"), &fecha, &rol, &texto],
        );
    }

    fn publicacion(&self, id: &str, texto: &str) {
        self.sql(
            "INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el)
             VALUES (?, '80001', ?, 'Docente, Ana', 'Tutor/a', '2026-10-02T09:00:00', ?, '2026-10-02T09:00:00')",
            &[&id, &id, &texto],
        );
    }

    fn practica(&self, id: &str, vencimiento: Option<&str>, entrega: Option<&str>) {
        self.sql(
            "INSERT OR REPLACE INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, previo, visto_el, cambio_el)
             VALUES ('1001', ?, ?, 'Unidad 1', 'Obligatoria', ?, ?, 0, '2026-10-01', '2026-10-01')",
            &[&id, &format!("TP {id}"), &vencimiento, &entrega],
        );
    }

    fn correccion(&self, fecha: &str, observaciones: &str) {
        self.sql(
            "INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, estado, observaciones, corrector, visto_el)
             VALUES ('1001', '90001', 'correccion', ?, 'A CORREGIR', ?, 'DOCENTE, ANA', ?)",
            &[&fecha, &observaciones, &fecha],
        );
    }

    fn filas(&self) -> Vec<Fila> {
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare("SELECT id, origen, estado, titulo, vence, propuesta_vence FROM recordatorios ORDER BY id").unwrap();
        consulta
            .query_map([], |f| {
                Ok(Fila { id: f.get(0)?, origen: f.get(1)?, estado: f.get(2)?, titulo: f.get(3)?, vence: f.get(4)?, propuesta_vence: f.get(5)? })
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn estados(&self) -> Vec<String> {
        self.filas().into_iter().map(|f| f.estado).collect()
    }

    fn vencimientos(&self) -> Vec<(String, Option<String>)> {
        self.filas().into_iter().map(|f| (f.vence, f.propuesta_vence)).collect()
    }

    fn fuentes(&self, id: i64) -> Vec<(String, String, String)> {
        let base = self.base.lock().unwrap();
        let mut consulta =
            base.conexion().prepare("SELECT tipo, fuente_id, enlace FROM recordatorio_fuentes WHERE recordatorio_id = ? ORDER BY tipo, fuente_id").unwrap();
        consulta.query_map([id], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }

    fn primero(&self) -> i64 {
        self.filas()[0].id
    }

    fn manual(&self, titulo: &str, vence: &str) -> i64 {
        self.recordatorios.crear_a_mano(&Manual { titulo: titulo.into(), vence: vence.into(), ..Manual::default() }).unwrap()
    }
}

fn fuente(tipo: &str, id: &str, enlace: &str) -> (String, String, String) {
    (tipo.into(), id.into(), enlace.into())
}

fn vencimiento(vence: &str, propuesta: Option<&str>) -> (String, Option<String>) {
    (vence.into(), propuesta.map(String::from))
}

// Detectados en MIeL

#[test]
fn un_plazo_en_un_mensaje_de_un_docente_crea_un_recordatorio_por_verificar_con_su_fuente() {
    let p = prueba("mensaje");
    p.mensaje("70002", Some("La entrega del TP 1 es el viernes 17/10 hasta las 23:59."));

    assert_eq!(p.recordatorios.refrescar().unwrap(), 1);

    let fila = &p.filas()[0];
    assert_eq!(
        (fila.origen.as_str(), fila.estado.as_str(), fila.titulo.as_str(), fila.vence.as_str()),
        ("miel", "por_verificar", "Asunto 70002", "2026-10-17T23:59")
    );
    assert_eq!(p.fuentes(fila.id), [fuente("mensaje", "70002", "/mensajeria/verEntrada/comision/1001/pag/1/from/entrada/id/70002")]);
}

#[test]
fn ignora_los_mensajes_de_alumnos_los_que_no_se_abrieron_y_los_plazos_que_ya_pasaron() {
    let p = prueba("ignorados");
    p.mensaje_de("70001", Some("La entrega es el 17/10."), "Alumno/a");
    p.mensaje("70002", None);
    p.mensaje("70003", Some("La entrega era el 2/10."));

    assert_eq!(p.recordatorios.refrescar().unwrap(), 0);
    assert_eq!(p.filas(), []);
}

#[test]
fn el_mismo_plazo_en_un_mensaje_y_en_el_foro_queda_como_un_solo_recordatorio_con_las_dos_fuentes() {
    let p = prueba("dos-fuentes");
    p.mensaje("70002", Some("La entrega del TP 1 es el 17/10."));
    p.publicacion("91", "Recuerden: la entrega del TP 1 es el 17/10 a las 23:59.");

    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.filas().len(), 1);
    let tipos: Vec<_> = p.fuentes(p.primero()).into_iter().map(|f| f.0).collect();
    assert_eq!(tipos, ["foro", "mensaje"]);
}

#[test]
fn no_lo_repite_en_la_vuelta_siguiente_ni_vuelve_a_crear_uno_descartado() {
    let p = prueba("descartado");
    p.mensaje("70002", Some("La entrega del TP 1 es el 17/10."));
    p.recordatorios.refrescar().unwrap();
    p.recordatorios.descartar(p.primero()).unwrap();

    assert_eq!(p.recordatorios.refrescar().unwrap(), 0);
    assert_eq!(p.estados(), ["descartado"]);
}

#[test]
fn lo_que_la_persona_edito_no_se_pisa_en_la_vuelta_siguiente() {
    let p = prueba("editado");
    p.mensaje("70002", Some("La entrega del TP 1 es el 17/10."));
    p.recordatorios.refrescar().unwrap();
    let id = p.primero();
    let cambios = Cambios { titulo: Some("TP 1 de Álgebra".into()), vence: Some("2026-10-17T20:00".into()), ..Cambios::default() };
    p.recordatorios.editar(id, &cambios).unwrap();

    p.mensaje("70004", Some("Otra vez: la entrega del TP 1 es el 17/10."));
    p.recordatorios.refrescar().unwrap();

    assert_eq!(
        p.filas(),
        [Fila {
            id,
            origen: "miel".into(),
            estado: "confirmado".into(),
            titulo: "TP 1 de Álgebra".into(),
            vence: "2026-10-17T20:00".into(),
            propuesta_vence: None
        }]
    );
    assert_eq!(p.fuentes(id).len(), 2);
}

#[test]
fn un_evento_futuro_del_calendario_crea_un_recordatorio_con_su_horario() {
    let p = prueba("evento");
    p.sql(
        "INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
         VALUES ('1001', '2026-10-30', 'Álgebra', 'Primer parcial', 'Aula 12', '19:00', 1, '2026-10-01')",
        &[],
    );

    p.recordatorios.refrescar().unwrap();

    let fila = &p.filas()[0];
    assert_eq!((fila.titulo.as_str(), fila.vence.as_str(), fila.estado.as_str()), ("Primer parcial", "2026-10-30T19:00", "por_verificar"));
}

#[test]
fn un_evento_que_no_es_una_entrega_ni_un_examen_no_crea_recordatorio() {
    let p = prueba("clase");
    p.sql(
        "INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
         VALUES ('1001', '2026-10-20', 'Álgebra', 'Clase de consulta', 'Aula 3', '18:00', 1, '2026-10-01'),
                (NULL, '2026-10-12', 'Calendario personal', 'Feriado', '', '', 1, '2026-10-01')",
        &[],
    );

    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.filas(), []);
}

#[test]
fn la_hora_de_un_evento_sale_del_principio_de_su_horario() {
    assert_eq!(hora_del_horario("19:00"), "19:00");
    assert_eq!(hora_del_horario("9:30 a 11:00"), "9:30");
    assert_eq!(hora_del_horario("19:005"), "19:00");
    assert_eq!(hora_del_horario("123:45"), "");
    assert_eq!(hora_del_horario("a las 19:00"), "");
    assert_eq!(hora_del_horario(""), "");
}

// Prórrogas

fn con_un_plazo(nombre: &str) -> Prueba {
    let p = prueba(nombre);
    p.mensaje("70002", Some("La entrega del TP 1 es el 17/10."));
    p.recordatorios.refrescar().unwrap();
    p
}

#[test]
fn una_prorroga_que_nombra_la_fecha_anterior_propone_la_nueva_en_ese_recordatorio() {
    let p = con_un_plazo("prorroga");
    p.publicacion("92", "Hay prórroga: el TP 1 pasa del 17/10 al 24/10.");

    assert_eq!(p.recordatorios.refrescar().unwrap(), 0);

    assert_eq!(p.vencimientos(), [vencimiento("2026-10-17T23:59", Some("2026-10-24T23:59"))]);
}

#[test]
fn aceptarla_cambia_la_fecha_y_rechazarla_la_deja_como_estaba() {
    let p = con_un_plazo("aceptar");
    p.publicacion("92", "Hay prórroga: el TP 1 pasa del 17/10 al 24/10.");
    p.recordatorios.refrescar().unwrap();
    let id = p.primero();

    p.recordatorios.aceptar_la_propuesta(id).unwrap();
    assert_eq!(p.vencimientos(), [vencimiento("2026-10-24T23:59", None)]);

    p.publicacion("93", "Nueva fecha: el TP 1 pasa del 24/10 al 31/10.");
    p.recordatorios.refrescar().unwrap();
    p.recordatorios.rechazar_la_propuesta(id).unwrap();
    assert_eq!(p.vencimientos(), [vencimiento("2026-10-24T23:59", None)]);
}

#[test]
fn sin_fecha_anterior_propone_solo_si_hay_un_unico_recordatorio_cerca() {
    let p = con_un_plazo("cerca");
    p.publicacion("92", "Se extiende la entrega hasta el 24/10.");

    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.vencimientos(), [vencimiento("2026-10-17T23:59", Some("2026-10-24T23:59"))]);
}

#[test]
fn con_dudas_sobre_a_cual_se_refiere_crea_uno_nuevo_por_verificar_en_vez_de_adivinar() {
    let p = con_un_plazo("dudas");
    p.mensaje("70005", Some("El parcial es el 20/10."));
    p.recordatorios.refrescar().unwrap();
    p.publicacion("92", "Se extiende la entrega hasta el 24/10.");

    p.recordatorios.refrescar().unwrap();

    assert_eq!(
        p.vencimientos(),
        [vencimiento("2026-10-17T23:59", None), vencimiento("2026-10-20T23:59", None), vencimiento("2026-10-24T23:59", None)]
    );
}

// Prácticas

#[test]
fn el_vencimiento_de_una_practica_crea_un_recordatorio_enlazado_y_si_cambia_en_miel_lo_propone() {
    let p = prueba("practica");
    p.practica("90001", Some("2026-10-20"), None);
    p.recordatorios.refrescar().unwrap();
    let fila = &p.filas()[0];
    assert_eq!((fila.titulo.as_str(), fila.vence.as_str()), ("TP 90001", "2026-10-20T23:59"));

    p.practica("90001", Some("2026-10-27"), None);
    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.vencimientos(), [vencimiento("2026-10-20T23:59", Some("2026-10-27T23:59"))]);
}

#[test]
fn un_vencimiento_con_hora_la_usa_y_uno_que_no_es_una_fecha_se_ignora() {
    let p = prueba("vencimientos");
    p.practica("90001", Some("2026-10-20T18:30:00"), None);
    p.practica("90002", Some("a confirmar"), None);

    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.vencimientos(), [vencimiento("2026-10-20T18:30", None)]);
}

#[test]
fn queda_entregado_cuando_miel_muestra_la_entrega() {
    let p = prueba("entregada");
    p.practica("90001", Some("2026-10-20"), None);
    p.recordatorios.refrescar().unwrap();

    p.practica("90001", Some("2026-10-20"), Some("2026-10-18T21:05:00"));
    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.estados(), ["entregado"]);
}

// Correcciones

#[test]
fn un_plazo_en_las_observaciones_crea_un_recordatorio_enlazado_a_la_practica() {
    let p = prueba("correccion");
    p.practica("90001", None, Some("2026-10-03T21:05:40"));
    p.correccion("2026-10-04T18:30:00", "Falta el ejercicio 3. Vuelvan a entregar antes del 24/10.");

    assert_eq!(p.recordatorios.refrescar().unwrap(), 1);

    let fila = &p.filas()[0];
    assert_eq!((fila.titulo.as_str(), fila.vence.as_str(), fila.estado.as_str()), ("TP 90001", "2026-10-24T23:59", "por_verificar"));
    assert_eq!(p.fuentes(fila.id), [fuente("correccion", "1001/90001/2026-10-04T18:30:00", "/portafolio/entregas/comision/1001/id/90001")]);
}

#[test]
fn la_entrega_anterior_a_la_correccion_no_lo_da_por_entregado_y_una_nueva_si() {
    let p = prueba("reentrega");
    p.practica("90001", None, Some("2026-10-03T21:05:40"));
    p.correccion("2026-10-04T18:30:00", "Vuelvan a entregar antes del 24/10.");
    p.recordatorios.refrescar().unwrap();
    assert_eq!(p.estados(), ["por_verificar"]);

    p.practica("90001", None, Some("2026-10-10T20:00:00"));
    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.estados(), ["entregado"]);
}

#[test]
fn una_reentrega_el_mismo_dia_de_la_correccion_con_la_lista_mostrando_solo_el_dia_cuenta() {
    let p = prueba("mismo-dia");
    p.practica("90001", None, Some("2026-10-03"));
    p.correccion("2026-10-04T10:00:00", "Vuelvan a entregar antes del 24/10.");
    p.recordatorios.refrescar().unwrap();

    p.practica("90001", None, Some("2026-10-04"));
    p.recordatorios.refrescar().unwrap();

    assert_eq!(p.estados(), ["entregado"]);
}

#[test]
fn con_el_detalle_abierto_manda_la_hora_del_historial() {
    let p = prueba("historial");
    p.practica("90001", None, Some("2026-10-04"));
    p.sql(
        "INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, visto_el)
         VALUES ('1001', '90001', 'entrega', '2026-10-04T08:00:00', 1, 'x')",
        &[],
    );
    p.correccion("2026-10-04T10:00:00", "Vuelvan a entregar antes del 24/10.");

    p.recordatorios.refrescar().unwrap();

    // La entrega es de antes de la corrección, del mismo día: no cuenta.
    assert_eq!(p.estados(), ["por_verificar"]);
}

// Avisos de cambio

#[test]
fn cargar_un_recordatorio_avisa_ya_guardado_para_que_google_calendar_lo_sume_enseguida() {
    let mut p = prueba("avisa");
    let vistos = Arc::new(Mutex::new(vec![]));
    let (anotados, base) = (vistos.clone(), p.base.clone());
    p.recordatorios.al_cambiar(move || {
        let titulos: Vec<String> =
            base.lock().unwrap().conexion().prepare("SELECT titulo FROM recordatorios").unwrap().query_map([], |f| f.get(0)).unwrap().map(Result::unwrap).collect();
        anotados.lock().unwrap().push(titulos);
    });

    p.manual("TP 2", "2026-10-10T23:59");

    assert_eq!(*vistos.lock().unwrap(), [vec!["TP 2".to_string()]]);
}

#[test]
fn cada_cambio_de_la_persona_tambien_avisa_y_lo_que_cambia_una_vuelta_no() {
    let mut p = prueba("avisos");
    let avisos = Arc::new(Mutex::new(0));
    let contados = avisos.clone();
    p.recordatorios.al_cambiar(move || *contados.lock().unwrap() += 1);
    p.mensaje("70002", Some("La entrega del TP 1 es el 17/10."));
    p.recordatorios.refrescar().unwrap();
    assert_eq!(*avisos.lock().unwrap(), 0);
    let id = p.primero();

    let r = &p.recordatorios;
    r.confirmar(id).unwrap();
    r.editar(id, &Cambios { notas: Some(Some("En PDF".into())), ..Cambios::default() }).unwrap();
    p.publicacion("92", "Hay prórroga: el TP 1 pasa del 17/10 al 24/10.");
    r.refrescar().unwrap();
    r.aceptar_la_propuesta(id).unwrap();
    p.publicacion("93", "Nueva fecha: el TP 1 pasa del 24/10 al 31/10.");
    r.refrescar().unwrap();
    r.rechazar_la_propuesta(id).unwrap();
    r.descartar(id).unwrap();
    r.reactivar(id).unwrap();
    r.marcar_entregado(id).unwrap();

    assert_eq!(*avisos.lock().unwrap(), 7);
}

// Estados

#[test]
fn uno_confirmado_vence_si_pasa_la_fecha_sin_entrega_y_uno_por_verificar_no() {
    let p = prueba("vence");
    let manual = p.manual("Leer el apunte", "2026-10-06T10:00");
    p.mensaje("70002", Some("La entrega del TP 1 es el 6/10 a las 09:00."));
    p.recordatorios.refrescar().unwrap();

    *p.ahora.lock().unwrap() = a_las(6, 12);
    p.recordatorios.refrescar().unwrap();

    let resumen: Vec<_> = p.filas().into_iter().map(|f| (if f.id == manual { "manual" } else { "miel" }, f.estado)).collect();
    assert_eq!(resumen, [("manual", "vencido".to_string()), ("miel", "por_verificar".to_string())]);
}

#[test]
fn uno_creado_a_mano_nace_confirmado_y_lo_entrego_otro_companero_lo_da_por_entregado() {
    let p = prueba("a-mano");
    let manual = Manual { titulo: "TP grupal".into(), vence: "2026-10-10T23:59".into(), formato: Some("PDF".into()), ..Manual::default() };
    let id = p.recordatorios.crear_a_mano(&manual).unwrap();
    let fila = &p.filas()[0];
    assert_eq!((fila.origen.as_str(), fila.estado.as_str()), ("manual", "confirmado"));

    p.recordatorios.marcar_entregado(id).unwrap();

    assert_eq!(p.estados(), ["entregado"]);
}

#[test]
fn uno_vencido_se_puede_descartar() {
    let p = prueba("vencido");
    let id = p.manual("Leer el apunte", "2026-10-06T10:00");
    *p.ahora.lock().unwrap() = a_las(6, 12);
    p.recordatorios.refrescar().unwrap();

    p.recordatorios.descartar(id).unwrap();

    assert_eq!(p.estados(), ["descartado"]);
}

#[test]
fn confirmar_o_editar_uno_por_verificar_lo_pasa_a_confirmado() {
    let p = prueba("confirmar");
    p.mensaje("70002", Some("La entrega del TP 1 es el 17/10."));
    p.mensaje("70003", Some("El parcial es el 20/10."));
    p.recordatorios.refrescar().unwrap();
    let filas = p.filas();

    p.recordatorios.confirmar(filas[0].id).unwrap();
    p.recordatorios.editar(filas[1].id, &Cambios { notas: Some(Some("Estudiar unidad 3".into())), ..Cambios::default() }).unwrap();

    assert_eq!(p.estados(), ["confirmado", "confirmado"]);
}

#[test]
fn reactivar_lo_deja_confirmado_o_vencido_si_la_fecha_ya_paso() {
    let p = prueba("reactivar");
    let futuro = p.manual("TP 2", "2026-10-10T23:59");
    let pasado = p.manual("Leer el apunte", "2026-10-06T10:00");
    p.recordatorios.descartar(futuro).unwrap();
    p.recordatorios.marcar_entregado(pasado).unwrap();
    *p.ahora.lock().unwrap() = a_las(6, 12);

    p.recordatorios.reactivar(futuro).unwrap();
    p.recordatorios.reactivar(pasado).unwrap();

    assert_eq!(p.estados(), ["confirmado", "vencido"]);
}

#[test]
fn editar_las_notas_con_none_las_deja_y_con_some_none_las_borra() {
    let p = prueba("notas");
    let manual = Manual { titulo: "TP".into(), vence: "2026-10-10T23:59".into(), notas: Some("En PDF".into()), ..Manual::default() };
    let id = p.recordatorios.crear_a_mano(&manual).unwrap();
    let notas = || -> Option<String> { p.base.lock().unwrap().conexion().query_row("SELECT notas FROM recordatorios", [], |f| f.get(0)).unwrap() };

    p.recordatorios.editar(id, &Cambios { titulo: Some("TP 2".into()), ..Cambios::default() }).unwrap();
    assert_eq!(notas(), Some("En PDF".into()));

    p.recordatorios.editar(id, &Cambios { notas: Some(None), ..Cambios::default() }).unwrap();
    assert_eq!(notas(), None);
    assert_eq!(p.filas()[0].titulo, "TP 2");
}
