//! El panel principal, leído de la base del espejo. Es la consulta de `src/core/panel/panel-query.ts`,
//! con el mismo resultado (`PanelData` de `src/shared/panel.ts`). No escribe nada.

use chrono::{DateTime, Duration, FixedOffset, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

/// Cuántas entregas y novedades muestra el panel; el resto queda en sus pantallas.
const MAX_PROXIMAS: i64 = 6;
const MAX_NOVEDADES: usize = 6;
/// Las novedades de docentes son las de la última semana.
const DIAS_DE_NOVEDADES: i64 = 7;

/// El ajuste con cuándo se escondió la ventana o se salió de la app por última vez (`SettingKey.closedAt`).
pub const CERRADA_EL: &str = "app_cerrada_el";

type Resultado<T> = rusqlite::Result<T>;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proxima {
    id: i64,
    titulo: String,
    materia: Option<String>,
    vence: String,
    estado: String,
    formato: Option<String>,
    entregada_el: Option<String>,
    enlace: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Fuente {
    tipo: String,
    frase: String,
    enlace: String,
    autor: Option<String>,
    fecha: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct PorVerificar {
    id: i64,
    titulo: String,
    materia: Option<String>,
    vence: String,
    fuente: Option<Fuente>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Prorroga {
    id: i64,
    titulo: String,
    materia: Option<String>,
    vence: String,
    propuesta: String,
    frase: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Novedad {
    key: String,
    tipo: &'static str,
    titulo: String,
    detalle: String,
    materia: Option<String>,
    visto_el: String,
    enlace: Option<String>,
    nuevo: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct MientrasCerrada {
    desde: String,
    mensajes: i64,
    publicaciones: i64,
    practicas: i64,
    correcciones: i64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Panel {
    proximas: Vec<Proxima>,
    por_verificar: Vec<PorVerificar>,
    prorrogas: Vec<Prorroga>,
    novedades: Vec<Novedad>,
    mientras_cerrada: Option<MientrasCerrada>,
}

/// `aaaa-mm-ddThh:mm` en hora local: el formato de `recordatorios.vence` (`localStamp` en TypeScript).
pub(crate) fn sello_local(ahora: DateTime<FixedOffset>) -> String {
    ahora.format("%Y-%m-%dT%H:%M").to_string()
}

/// Como `Date.toISOString()`: así guarda la app de Electron cuándo vio cada cosa.
pub(crate) fn iso(momento: DateTime<FixedOffset>) -> String {
    momento.with_timezone(&Utc).to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(crate) fn enlace_de_practica(comision_id: &str, practica_id: &str) -> String {
    format!("/portafolio/entregas/comision/{comision_id}/id/{practica_id}")
}

/// Como `isTeacher` de `src/core/miel/pages.ts`.
pub(crate) fn es_docente(rol: &str) -> bool {
    !rol.trim().is_empty() && !rol.to_lowercase().contains("alumn")
}

/// `cerrada_el` es cuándo se escondió la ventana o se salió de la app de Electron por última vez (ISO),
/// o `None` si nunca pasó: lo que la app vio después cuenta como novedad "mientras no estabas".
pub fn leer(base: &Connection, ahora: DateTime<FixedOffset>, cerrada_el: Option<&str>) -> Resultado<Panel> {
    let ahora_local = sello_local(ahora);
    Ok(Panel {
        proximas: proximas(base, &ahora_local)?,
        por_verificar: por_verificar(base, &ahora_local)?,
        prorrogas: prorrogas(base)?,
        novedades: novedades(base, &iso(ahora - Duration::days(DIAS_DE_NOVEDADES)), cerrada_el)?,
        mientras_cerrada: match cerrada_el {
            Some(desde) => mientras_cerrada(base, desde)?,
            None => None,
        },
    })
}

fn proximas(base: &Connection, ahora: &str) -> Resultado<Vec<Proxima>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, c.nombre AS materia, r.vence, r.estado, r.formato, p.entrega, r.comision_id, r.practica_id,
                (SELECT f.enlace FROM recordatorio_fuentes f WHERE f.recordatorio_id = r.id ORDER BY f.rowid LIMIT 1) AS fuente
         FROM recordatorios r
         LEFT JOIN comisiones c ON c.id = r.comision_id
         LEFT JOIN practicas p ON p.comision_id = r.comision_id AND p.id = r.practica_id
         WHERE r.estado IN ('por_verificar', 'confirmado', 'entregado') AND r.vence >= ?
         ORDER BY r.vence, r.id
         LIMIT ?",
    )?;
    consulta
        .query_map(params![ahora, MAX_PROXIMAS], |fila| {
            let comision: Option<String> = fila.get("comision_id")?;
            let practica: Option<String> = fila.get("practica_id")?;
            Ok(Proxima {
                id: fila.get("id")?,
                titulo: fila.get("titulo")?,
                materia: fila.get("materia")?,
                vence: fila.get("vence")?,
                estado: fila.get("estado")?,
                formato: fila.get("formato")?,
                entregada_el: fila.get("entrega")?,
                enlace: match (comision, practica) {
                    (Some(c), Some(p)) => Some(enlace_de_practica(&c, &p)),
                    _ => fila.get("fuente")?,
                },
            })
        })?
        .collect()
}

/// Recordatorios detectados que todavía no pasaron: los vencidos ya no tiene sentido confirmarlos.
fn por_verificar(base: &Connection, ahora: &str) -> Resultado<Vec<PorVerificar>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, c.nombre AS materia, r.vence
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.estado = 'por_verificar' AND r.vence >= ?
         ORDER BY r.vence, r.id",
    )?;
    let filas = consulta
        .query_map([ahora], |fila| {
            Ok((fila.get(0)?, fila.get(1)?, fila.get(2)?, fila.get(3)?))
        })?
        .collect::<Resultado<Vec<(i64, String, Option<String>, String)>>>()?;
    filas
        .into_iter()
        .map(|(id, titulo, materia, vence)| Ok(PorVerificar { id, titulo, materia, vence, fuente: fuente(base, id)? }))
        .collect()
}

fn prorrogas(base: &Connection) -> Resultado<Vec<Prorroga>> {
    let mut consulta = base.prepare(
        "SELECT r.id, r.titulo, c.nombre AS materia, r.vence, r.propuesta_vence, r.propuesta_frase
         FROM recordatorios r LEFT JOIN comisiones c ON c.id = r.comision_id
         WHERE r.propuesta_vence IS NOT NULL AND r.estado IN ('por_verificar', 'confirmado', 'vencido')
         ORDER BY r.propuesta_vence, r.id",
    )?;
    consulta
        .query_map([], |fila| {
            Ok(Prorroga {
                id: fila.get(0)?,
                titulo: fila.get(1)?,
                materia: fila.get(2)?,
                vence: fila.get(3)?,
                propuesta: fila.get(4)?,
                frase: fila.get(5)?,
            })
        })?
        .collect()
}

/// De dónde salió un recordatorio: la primera fuente que se le anotó, con su autor y fecha.
pub(crate) fn fuente(base: &Connection, recordatorio: i64) -> Resultado<Option<Fuente>> {
    let Some((tipo, fuente_id, frase, enlace)) = base
        .query_row(
            "SELECT tipo, fuente_id, frase, enlace FROM recordatorio_fuentes WHERE recordatorio_id = ? ORDER BY rowid LIMIT 1",
            [recordatorio],
            |fila| Ok((fila.get::<_, String>(0)?, fila.get::<_, String>(1)?, fila.get(2)?, fila.get(3)?)),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let autor_y_fecha = |fila: &Row| Ok((fila.get::<_, Option<String>>(0)?, fila.get::<_, Option<String>>(1)?));
    let autor = match tipo.as_str() {
        "mensaje" => base
            .query_row("SELECT remitente, fecha FROM mensajes WHERE id = ?", [&fuente_id], autor_y_fecha)
            .optional()?,
        "foro" => base
            .query_row("SELECT autor, fecha FROM foro_publicaciones WHERE id = ?", [&fuente_id], autor_y_fecha)
            .optional()?,
        // `fuente_id` es `<comisión>/<práctica>/<fecha>`: por partes se busca con la clave primaria.
        "correccion" => {
            let partes: Vec<&str> = fuente_id.splitn(3, '/').collect();
            match partes[..] {
                [comision, practica, fecha] => base
                    .query_row(
                        "SELECT corrector, fecha FROM practica_historial
                         WHERE comision_id = ? AND practica_id = ? AND tipo = 'correccion' AND fecha = ?",
                        [comision, practica, fecha],
                        autor_y_fecha,
                    )
                    .optional()?,
                _ => None,
            }
        }
        _ => None,
    };
    let (autor, fecha) = autor.unwrap_or((None, None));
    Ok(Some(Fuente { tipo, frase, enlace, autor, fecha }))
}

/// Mensajes y publicaciones de docentes, correcciones y prácticas nuevas de la última semana.
fn novedades(base: &Connection, desde: &str, cerrada_el: Option<&str>) -> Resultado<Vec<Novedad>> {
    let es_nueva = |visto_el: &str| cerrada_el.is_some_and(|cerrada| visto_el > cerrada);
    let mut lista = Vec::new();

    let mut mensajes = base.prepare(
        "SELECT m.id, m.comision_id, m.asunto, m.remitente, m.rol, c.nombre, m.visto_el
         FROM mensajes m JOIN comisiones c ON c.id = m.comision_id
         WHERE m.previo = 0 AND m.visto_el >= ?",
    )?;
    let filas = mensajes.query_map([desde], |fila| {
        Ok((
            fila.get::<_, String>(0)?,
            fila.get::<_, String>(1)?,
            fila.get::<_, String>(2)?,
            fila.get::<_, String>(3)?,
            fila.get::<_, Option<String>>(4)?,
            fila.get::<_, String>(5)?,
            fila.get::<_, String>(6)?,
        ))
    })?;
    for fila in filas {
        let (id, comision, asunto, remitente, rol, materia, visto_el) = fila?;
        // Sin abrir no se sabe el rol: se muestra igual, porque casi todos los mensajes son de docentes.
        if rol.as_deref().is_some_and(|rol| !es_docente(rol)) {
            continue;
        }
        lista.push(Novedad {
            key: format!("mensaje:{id}"),
            tipo: "mensaje",
            titulo: asunto,
            detalle: match rol.as_deref() {
                Some(rol) if !rol.is_empty() => format!("{remitente}, {rol}"),
                _ => remitente,
            },
            materia: Some(materia),
            nuevo: es_nueva(&visto_el),
            visto_el,
            enlace: Some(format!("/mensajeria/verEntrada/comision/{comision}/pag/1/from/entrada/id/{id}")),
        });
    }

    let mut publicaciones = base.prepare(
        "SELECT p.id, p.tema_id, t.comision_id, t.titulo, p.autor, p.rol, c.nombre, p.visto_el
         FROM foro_publicaciones p JOIN foro_temas t ON t.id = p.tema_id JOIN comisiones c ON c.id = t.comision_id
         WHERE p.previo = 0 AND p.visto_el >= ?",
    )?;
    let filas = publicaciones.query_map([desde], |fila| {
        Ok((
            fila.get::<_, String>(0)?,
            fila.get::<_, String>(1)?,
            fila.get::<_, String>(2)?,
            fila.get::<_, String>(3)?,
            fila.get::<_, String>(4)?,
            fila.get::<_, String>(5)?,
            fila.get::<_, String>(6)?,
            fila.get::<_, String>(7)?,
        ))
    })?;
    for fila in filas {
        let (id, tema, comision, titulo, autor, rol, materia, visto_el) = fila?;
        lista.push(Novedad {
            key: format!("foro:{id}"),
            tipo: "foro",
            titulo,
            detalle: format!("{autor}, {rol}"),
            materia: Some(materia),
            nuevo: es_nueva(&visto_el),
            visto_el,
            enlace: Some(format!("/forov2/mensajes/comision/{comision}/tema/{tema}")),
        });
    }

    let mut practicas = base.prepare(
        "SELECT p.id, p.comision_id, p.nombre, p.estado, p.nota, c.nombre, p.visto_el, p.cambio_el, p.correccion
         FROM practicas p JOIN comisiones c ON c.id = p.comision_id
         WHERE p.id <> '0' AND ((p.previo = 0 AND p.visto_el >= ?1)
           OR (p.correccion IS NOT NULL AND p.cambio_el >= ?1 AND p.cambio_el > p.visto_el))",
    )?;
    let filas = practicas.query_map([desde], |fila| {
        Ok((
            fila.get::<_, String>(0)?,
            fila.get::<_, String>(1)?,
            fila.get::<_, String>(2)?,
            fila.get::<_, Option<String>>(3)?,
            fila.get::<_, Option<String>>(4)?,
            fila.get::<_, String>(5)?,
            fila.get::<_, String>(6)?,
            fila.get::<_, String>(7)?,
            fila.get::<_, Option<String>>(8)?,
        ))
    })?;
    for fila in filas {
        let (id, comision, nombre, estado, nota, materia, visto_el, cambio_el, correccion) = fila?;
        let corregida = correccion.is_some() && cambio_el > visto_el;
        let momento = if corregida { cambio_el } else { visto_el };
        lista.push(Novedad {
            key: format!("{}:{comision}:{id}", if corregida { "correccion" } else { "practica" }),
            tipo: if corregida { "correccion" } else { "practica" },
            titulo: if corregida { format!("Corrección de {nombre}") } else { format!("Práctica nueva: {nombre}") },
            detalle: if corregida {
                let nota = nota.filter(|nota| !nota.is_empty()).map(|nota| format!("nota {nota}"));
                [estado.filter(|estado| !estado.is_empty()), nota].into_iter().flatten().collect::<Vec<_>>().join(", ")
            } else {
                materia.clone()
            },
            materia: Some(materia),
            nuevo: es_nueva(&momento),
            visto_el: momento,
            enlace: Some(enlace_de_practica(&comision, &id)),
        });
    }

    // Lo más reciente primero; a igual momento, en el orden en que se juntaron (como el `sort` de JavaScript).
    lista.sort_by(|a, b| b.visto_el.cmp(&a.visto_el));
    lista.truncate(MAX_NOVEDADES);
    Ok(lista)
}

fn mientras_cerrada(base: &Connection, desde: &str) -> Resultado<Option<MientrasCerrada>> {
    let contar = |sql: &str| base.query_row(sql, [desde], |fila| fila.get::<_, i64>(0));
    let resultado = MientrasCerrada {
        desde: desde.to_string(),
        mensajes: contar("SELECT COUNT(*) FROM mensajes WHERE previo = 0 AND visto_el > ?")?,
        publicaciones: contar("SELECT COUNT(*) FROM foro_publicaciones WHERE previo = 0 AND visto_el > ?")?,
        practicas: contar("SELECT COUNT(*) FROM practicas WHERE id <> '0' AND previo = 0 AND visto_el > ?")?,
        correcciones: contar(
            "SELECT COUNT(*) FROM practicas WHERE correccion IS NOT NULL AND cambio_el > visto_el AND cambio_el > ?",
        )?,
    };
    let total = resultado.mensajes + resultado.publicaciones + resultado.practicas + resultado.correcciones;
    Ok((total > 0).then_some(resultado))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    /// Miércoles 14/10/2026, 15:02 en Buenos Aires.
    fn ahora() -> DateTime<FixedOffset> {
        FixedOffset::west_opt(3 * 3600).unwrap().with_ymd_and_hms(2026, 10, 14, 15, 2, 0).unwrap()
    }

    /// Como lo guarda la app de Electron: el día y la hora de Buenos Aires, en ISO.
    fn iso_ba(dia: u32, hora: u32, minuto: u32) -> String {
        iso(FixedOffset::west_opt(3 * 3600).unwrap().with_ymd_and_hms(2026, 10, dia, hora, minuto, 0).unwrap())
    }

    /// Una base vacía con el esquema de la app de Electron y una comisión.
    fn base() -> Connection {
        let base = Connection::open_in_memory().unwrap();
        base.execute_batch(include_str!("../../fixtures/espejo/esquema.sql")).unwrap();
        base.execute(
            "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida)
             VALUES ('1001', 'Matemática Discreta', '3621', '01-1300', 'Alumno/a', 0, 1)",
            [],
        )
        .unwrap();
        base
    }

    fn recordatorio(base: &Connection, id: i64, titulo: &str, vence: &str, estado: &str, practica: Option<&str>, propuesta: Option<&str>) {
        base.execute(
            "INSERT INTO recordatorios (id, origen, estado, titulo, vence, comision_id, practica_id, propuesta_vence, propuesta_frase, creado_el, cambio_el)
             VALUES (?, 'miel', ?, ?, ?, '1001', ?, ?, ?, '2026-10-01T10:00', '2026-10-01T10:00')",
            params![id, estado, titulo, vence, practica, propuesta, propuesta.map(|_| "Se extiende hasta el 21/10.")],
        )
        .unwrap();
    }

    fn mensaje(base: &Connection, id: &str, visto_el: &str, rol: Option<&str>, previo: i64) {
        base.execute(
            "INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el, rol, texto)
             VALUES (?, '1001', '2026-10-14T09:12:00', 'Ficción, Beatriz', ?, 0, 0, 0, ?, ?, ?, NULL)",
            params![id, format!("Asunto {id}"), previo, visto_el, rol],
        )
        .unwrap();
    }

    fn panel(base: &Connection, cerrada_el: Option<&str>) -> Panel {
        leer(base, ahora(), cerrada_el).unwrap()
    }

    #[test]
    fn las_proximas_son_las_que_no_pasaron_sin_descartadas_ni_vencidas() {
        let base = base();
        recordatorio(&base, 1, "TP 3", "2026-10-24T20:00", "por_verificar", None, None);
        recordatorio(&base, 2, "TPO N°2: Relaciones", "2026-10-14T23:30", "confirmado", None, None);
        recordatorio(&base, 3, "TP viejo", "2026-10-01T23:59", "confirmado", None, None);
        recordatorio(&base, 4, "Descartado", "2026-10-20T10:00", "descartado", None, None);
        recordatorio(&base, 5, "Vencido", "2026-10-13T10:00", "vencido", None, None);

        let proximas: Vec<_> = panel(&base, None).proximas.into_iter().map(|p| (p.titulo, p.estado)).collect();
        assert_eq!(
            proximas,
            [("TPO N°2: Relaciones".into(), "confirmado".into()), ("TP 3".into(), "por_verificar".into())]
        );
    }

    #[test]
    fn con_la_practica_enlazada_muestra_si_se_entrego_y_enlaza_a_la_practica() {
        let base = base();
        base.execute(
            "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, previo, visto_el, cambio_el)
             VALUES ('1001', '613', 'Unidad 4: 6.13 Barreras.dat', 'Unidad 4', 'Obligatoria', NULL, '2026-10-12T18:05:00', 1, ?, ?)",
            [iso_ba(1, 10, 0), iso_ba(12, 18, 0)],
        )
        .unwrap();
        recordatorio(&base, 1, "Unidad 4: 6.13 Barreras.dat", "2026-10-20T08:00", "entregado", Some("613"), None);

        let proxima = &panel(&base, None).proximas[0];
        assert_eq!(proxima.estado, "entregado");
        assert_eq!(proxima.entregada_el.as_deref(), Some("2026-10-12T18:05:00"));
        assert_eq!(proxima.materia.as_deref(), Some("Matemática Discreta"));
        assert_eq!(proxima.enlace.as_deref(), Some("/portafolio/entregas/comision/1001/id/613"));
    }

    #[test]
    fn por_verificar_trae_la_frase_original_y_quien_la_escribio() {
        let base = base();
        mensaje(&base, "70002", &iso_ba(14, 9, 12), Some("Tutor/a"), 0);
        recordatorio(&base, 1, "TP 3", "2026-10-24T20:00", "por_verificar", None, None);
        base.execute(
            "INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace)
             VALUES (1, 'mensaje', '70002', 'El TP 3 se entrega hasta el viernes 24/10 a las 20:00.', '/mensajeria/verEntrada/x')",
            [],
        )
        .unwrap();

        assert_eq!(
            serde_json::to_value(&panel(&base, None).por_verificar).unwrap(),
            json!([{
                "id": 1,
                "titulo": "TP 3",
                "materia": "Matemática Discreta",
                "vence": "2026-10-24T20:00",
                "fuente": {
                    "tipo": "mensaje",
                    "frase": "El TP 3 se entrega hasta el viernes 24/10 a las 20:00.",
                    "enlace": "/mensajeria/verEntrada/x",
                    "autor": "Ficción, Beatriz",
                    "fecha": "2026-10-14T09:12:00"
                }
            }])
        );
    }

    #[test]
    fn de_una_correccion_trae_quien_corrigio_y_cuando() {
        let base = base();
        base.execute(
            "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, entrega, correccion, previo, visto_el, cambio_el)
             VALUES ('1001', '90001', 'CAJA NEGRA', '', 'Obligatoria', '2026-10-03T21:05:40', '2026-10-06T18:30:00', 0, 'x', 'x')",
            [],
        )
        .unwrap();
        base.execute(
            "INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, estado, observaciones, corrector, visto_el)
             VALUES ('1001', '90001', 'correccion', '2026-10-06T18:30:00', 'A CORREGIR', 'Vuelvan a entregar antes del 24/10.', 'Ficción, Beatriz', 'x')",
            [],
        )
        .unwrap();
        recordatorio(&base, 1, "CAJA NEGRA", "2026-10-24T23:59", "por_verificar", Some("90001"), None);
        base.execute(
            "INSERT INTO recordatorio_fuentes (recordatorio_id, tipo, fuente_id, frase, enlace)
             VALUES (1, 'correccion', '1001/90001/2026-10-06T18:30:00', 'Vuelvan a entregar antes del 24/10.', '/portafolio/entregas/comision/1001/id/90001')",
            [],
        )
        .unwrap();

        let fuente = panel(&base, None).por_verificar.remove(0).fuente.unwrap();
        assert_eq!((fuente.tipo.as_str(), fuente.autor.as_deref()), ("correccion", Some("Ficción, Beatriz")));
        assert_eq!(fuente.fecha.as_deref(), Some("2026-10-06T18:30:00"));
    }

    #[test]
    fn uno_que_ya_paso_no_se_ofrece_para_confirmar() {
        let base = base();
        recordatorio(&base, 1, "TP viejo", "2026-10-10T20:00", "por_verificar", None, None);
        assert_eq!(panel(&base, None).por_verificar, []);
    }

    #[test]
    fn las_prorrogas_muestran_la_fecha_de_antes_y_la_nueva() {
        let base = base();
        recordatorio(&base, 1, "CAJA BLANCA", "2026-10-16T23:59", "confirmado", None, Some("2026-10-21T23:59"));
        assert_eq!(
            serde_json::to_value(&panel(&base, None).prorrogas).unwrap(),
            json!([{
                "id": 1,
                "titulo": "CAJA BLANCA",
                "materia": "Matemática Discreta",
                "vence": "2026-10-16T23:59",
                "propuesta": "2026-10-21T23:59",
                "frase": "Se extiende hasta el 21/10."
            }])
        );
    }

    #[test]
    fn novedades_de_docentes_sin_alumnos_ni_lo_de_antes_de_instalar() {
        let base = base();
        mensaje(&base, "1", &iso_ba(14, 9, 0), Some("Tutor/a"), 0);
        mensaje(&base, "2", &iso_ba(14, 10, 0), None, 0);
        mensaje(&base, "3", &iso_ba(14, 11, 0), Some("Alumno/a"), 0);
        mensaje(&base, "4", &iso_ba(14, 12, 0), Some("Tutor/a"), 1);

        let claves: Vec<_> = panel(&base, None).novedades.into_iter().map(|n| n.key).collect();
        assert_eq!(claves, ["mensaje:2", "mensaje:1"]);
    }

    #[test]
    fn marca_lo_nuevo_desde_que_se_cerro_y_deja_afuera_lo_de_hace_mas_de_una_semana() {
        let base = base();
        mensaje(&base, "1", &iso_ba(13, 22, 0), Some("Tutor/a"), 0);
        mensaje(&base, "2", &iso_ba(14, 9, 0), Some("Tutor/a"), 0);
        mensaje(&base, "3", &iso_ba(5, 9, 0), Some("Tutor/a"), 0);

        let novedades: Vec<_> =
            panel(&base, Some(&iso_ba(13, 23, 58))).novedades.into_iter().map(|n| (n.key, n.nuevo)).collect();
        assert_eq!(novedades, [("mensaje:2".into(), true), ("mensaje:1".into(), false)]);
    }

    #[test]
    fn las_novedades_incluyen_foro_correcciones_y_practicas_nuevas() {
        let base = base();
        base.execute(
            "INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer, previo, visto_el, cambio_el)
             VALUES ('80001', '1001', 'Clase de consulta', '', 1, 1, 1, NULL, 0, 0, ?1, ?1)",
            [iso_ba(14, 11, 0)],
        )
        .unwrap();
        base.execute(
            "INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el)
             VALUES ('91', '80001', '91', 'Ficción, Elisa', 'Tutor/a', '2026-10-14T11:20:00', 'El jueves a las 19.', ?)",
            [iso_ba(14, 11, 20)],
        )
        .unwrap();
        base.execute(
            "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, correccion, estado, nota, previo, visto_el, cambio_el)
             VALUES ('1001', '50', 'CAJA NEGRA', 'U3', 'Grupal', '2026-10-13', 'VISTO', '8', 1, ?, ?),
                    ('1001', '72', '7.2 Listas enlazadas', 'U5', 'Obligatoria', NULL, NULL, NULL, 0, ?, ?)",
            [iso_ba(1, 10, 0), iso_ba(13, 16, 15), iso_ba(13, 10, 5), iso_ba(13, 10, 5)],
        )
        .unwrap();

        let novedades: Vec<_> =
            panel(&base, None).novedades.into_iter().map(|n| (n.tipo, n.titulo, n.detalle)).collect();
        assert_eq!(
            novedades,
            [
                ("foro", "Clase de consulta".into(), "Ficción, Elisa, Tutor/a".into()),
                ("correccion", "Corrección de CAJA NEGRA".into(), "VISTO, nota 8".into()),
                ("practica", "Práctica nueva: 7.2 Listas enlazadas".into(), "Matemática Discreta".into()),
            ]
        );
    }

    #[test]
    fn cuenta_lo_que_llego_mientras_estuvo_cerrada() {
        let base = base();
        mensaje(&base, "1", &iso_ba(13, 20, 0), Some("Tutor/a"), 0);
        mensaje(&base, "2", &iso_ba(14, 9, 0), Some("Tutor/a"), 0);
        mensaje(&base, "3", &iso_ba(14, 10, 0), Some("Tutor/a"), 0);

        let cerrada = iso_ba(13, 23, 58);
        assert_eq!(
            panel(&base, Some(&cerrada)).mientras_cerrada,
            Some(MientrasCerrada { desde: cerrada, mensajes: 2, publicaciones: 0, practicas: 0, correcciones: 0 })
        );
    }

    #[test]
    fn mientras_cerrada_no_aparece_la_primera_vez_ni_si_no_llego_nada() {
        let base = base();
        mensaje(&base, "1", &iso_ba(13, 20, 0), Some("Tutor/a"), 0);
        assert_eq!(panel(&base, None).mientras_cerrada, None);
        assert_eq!(panel(&base, Some(&iso_ba(13, 23, 58))).mientras_cerrada, None);
    }

    #[test]
    fn las_fechas_salen_como_las_de_javascript() {
        assert_eq!(sello_local(ahora()), "2026-10-14T15:02");
        assert_eq!(iso(ahora()), "2026-10-14T18:02:00.000Z");
    }

    #[test]
    fn el_panel_sale_con_los_nombres_de_la_interfaz() {
        let claves: Vec<String> = match serde_json::to_value(panel(&base(), None)).unwrap() {
            serde_json::Value::Object(mapa) => mapa.keys().cloned().collect(),
            _ => unreachable!(),
        };
        assert_eq!(claves, ["mientrasCerrada", "novedades", "porVerificar", "prorrogas", "proximas"]);
    }
}
