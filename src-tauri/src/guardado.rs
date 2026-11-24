//! Lo que se lee de MIeL, guardado en la base propia, como `MielStore` (`src/core/db/miel-store.ts`).
//! Cada sección distingue la primera lectura (lo que ya estaba es el punto de partida, "lo previo",
//! no una novedad) de las siguientes, y cada guardado devuelve cuántas novedades trajo.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, FixedOffset, Local};
use rusqlite::types::Value as Dato;
use rusqlite::{params, params_from_iter, OptionalExtension, Transaction};
use serde::Serialize;

use crate::base::{Base, ErrorDeBase, Reloj, NOMBRE};
use crate::paginas::{
    es_docente, CarpetaMaterial, Comision, Evento, MensajeCompleto, MensajeResumen, PasoHistorial, Practica, PublicacionForo,
    TemaForo,
};
use crate::panel::iso;

/// Última vez que se revisaron las prácticas y el calendario, que no tienen contador.
pub const ULTIMA_REVISION_COMPLETA: &str = "ultima_revision_completa";
/// Primera lectura del calendario; antes de eso todos los eventos cuentan como previos.
const CALENDARIO_LEIDO_EL: &str = "calendario_leido_el";

/// De lo previo se abre solo lo de la última semana: lo más viejo rara vez trae un plazo que no haya
/// pasado, y así lo previo termina en las primeras vueltas.
const DIAS_DE_LO_PREVIO: i64 = 7;

/// Entrega y corrección que muestra la lista de prácticas: si no coinciden con `detalle_de`, hay que
/// abrir el detalle.
const CLAVE_DEL_DETALLE: &str = "COALESCE(entrega, '') || '|' || COALESCE(correccion, '')";

const ESTADO_DE_LA_PRACTICA: [&str; 5] = ["vencimiento", "entrega", "correccion", "estado", "nota"];

/// Una comisión como quedó guardada, con lo que la vuelta necesita para decidir qué leer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComisionGuardada {
    pub id: String,
    pub nombre: String,
    pub codigo: String,
    pub comision: String,
    pub rol: String,
    pub seguida: bool,
    /// Contadores de la página principal la última vez que se leyó cada sección; `None` = nunca.
    pub mensajes_sin_leer: Option<i64>,
    pub foro_sin_leer: Option<i64>,
    pub practicas_leidas_el: Option<String>,
    pub material_leido_el: Option<String>,
}

type Resultado<T> = Result<T, ErrorDeBase>;

pub struct Guardado {
    base: Arc<Mutex<Base>>,
    reloj: Reloj,
}

impl Guardado {
    pub fn new(base: Arc<Mutex<Base>>, reloj: Reloj) -> Guardado {
        Guardado { base, reloj }
    }

    pub fn comisiones(&self) -> Resultado<Vec<ComisionGuardada>> {
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(
            "SELECT id, nombre, codigo, comision, rol, seguida, mensajes_sin_leer, foro_sin_leer, practicas_leidas_el,
               material_leido_el FROM comisiones ORDER BY orden",
        )?;
        let filas = consulta.query_map([], |fila| {
            Ok(ComisionGuardada {
                id: fila.get(0)?,
                nombre: fila.get(1)?,
                codigo: fila.get(2)?,
                comision: fila.get(3)?,
                rol: fila.get(4)?,
                seguida: fila.get::<_, i64>(5)? == 1,
                mensajes_sin_leer: fila.get(6)?,
                foro_sin_leer: fila.get(7)?,
                practicas_leidas_el: fila.get(8)?,
                material_leido_el: fila.get(9)?,
            })
        })?;
        Ok(filas.collect::<rusqlite::Result<_>>()?)
    }

    /// Deja la lista de comisiones igual a la de MIeL: agrega las nuevas y borra, con todos sus datos,
    /// las que ya no están. Devuelve los números de las que agregó.
    pub fn guardar_comisiones(&self, lista: &[Comision], nombre: Option<&str>) -> Resultado<Vec<String>> {
        self.escribir(|tx| {
            if let Some(nombre) = nombre.filter(|nombre| !nombre.is_empty()) {
                anotar_ajuste(tx, NOMBRE, nombre)?;
            }
            let mut conocidas: HashSet<String> = ids(tx, "SELECT id FROM comisiones", [])?.into_iter().collect();
            let mut agregadas = vec![];
            for (orden, c) in lista.iter().enumerate() {
                if conocidas.remove(&c.id) {
                    tx.execute(
                        "UPDATE comisiones SET nombre = ?, codigo = ?, comision = ?, rol = ?, orden = ? WHERE id = ?",
                        params![c.nombre, c.codigo, c.comision, c.rol, orden as i64, c.id],
                    )?;
                } else {
                    tx.execute(
                        "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida) VALUES (?, ?, ?, ?, ?, ?, ?)",
                        params![c.id, c.nombre, c.codigo, c.comision, c.rol, orden as i64, marca(es_de_la_carrera(c))],
                    )?;
                    agregadas.push(c.id.clone());
                }
            }
            // Una lista vacía puede ser un problema pasajero de MIeL: no alcanza para borrar todo.
            if !lista.is_empty() {
                for id in conocidas {
                    tx.execute("DELETE FROM comisiones WHERE id = ?", [id])?;
                }
            }
            Ok(agregadas)
        })
    }

    /// Guarda la bandeja de una comisión. Devuelve cuántos mensajes son novedad.
    pub fn guardar_bandeja(&self, comision_id: &str, mensajes: &[MensajeResumen], sin_leer: i64) -> Resultado<i64> {
        self.escribir(|tx| {
            let primera = primera_lectura(tx, comision_id, "mensajes_sin_leer")?;
            let mut novedades = 0;
            for m in mensajes {
                if existe(tx, "SELECT 1 FROM mensajes WHERE id = ?", [&m.id])? {
                    tx.execute("UPDATE mensajes SET leido = ? WHERE id = ?", params![marca(m.leido), m.id])?;
                    continue;
                }
                tx.execute(
                    "INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        m.id, comision_id, m.fecha, m.remitente, m.asunto, marca(m.leido), marca(m.adjunto), marca(m.de_practica),
                        marca(primera), self.sello()
                    ],
                )?;
                if !primera {
                    novedades += 1;
                }
            }
            tx.execute("UPDATE comisiones SET mensajes_sin_leer = ? WHERE id = ?", params![sin_leer, comision_id])?;
            Ok(novedades)
        })
    }

    /// Guarda los temas del foro de una comisión. Devuelve cuántos son nuevos o tienen mensajes nuevos.
    pub fn guardar_temas(&self, comision_id: &str, temas: &[TemaForo], sin_leer: i64) -> Resultado<i64> {
        self.escribir(|tx| {
            let primera = primera_lectura(tx, comision_id, "foro_sin_leer")?;
            let mut novedades = 0;
            for t in temas {
                let guardado: Option<(i64, Option<String>)> = tx
                    .query_row("SELECT mensajes, ultimo_mensaje FROM foro_temas WHERE id = ?", [&t.id], |f| Ok((f.get(0)?, f.get(1)?)))
                    .optional()?;
                let Some((mensajes, ultimo_mensaje)) = guardado else {
                    // Los temas de la primera lectura cuentan como ya leídos: no se abren.
                    tx.execute(
                        "INSERT INTO foro_temas (id, comision_id, titulo, descripcion, publico, abierto, mensajes, ultimo_mensaje, sin_leer,
                           previo, visto_el, cambio_el, leido_mensajes, leido_hasta)
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                        params![
                            t.id, comision_id, t.titulo, t.descripcion, marca(t.publico), marca(t.abierto), t.mensajes,
                            t.ultimo_mensaje, t.sin_leer, marca(primera), self.sello(), self.sello(),
                            primera.then_some(t.mensajes), if primera { t.ultimo_mensaje.clone() } else { None }
                        ],
                    )?;
                    if !primera {
                        novedades += 1;
                    }
                    continue;
                };

                // Un tema ya guardado en una primera lectura es de una materia que se volvió a seguir: lo que
                // publicaron mientras no se seguía es lo previo, no se abre ni cuenta como novedad.
                let cambio = !primera && (mensajes != t.mensajes || ultimo_mensaje != t.ultimo_mensaje);
                tx.execute(
                    "UPDATE foro_temas SET titulo = ?, descripcion = ?, publico = ?, abierto = ?, mensajes = ?, ultimo_mensaje = ?,
                       sin_leer = ?,
                       cambio_el = CASE WHEN ? THEN ? ELSE cambio_el END,
                       leido_mensajes = CASE WHEN ? THEN ? ELSE leido_mensajes END,
                       leido_hasta = CASE WHEN ? THEN ? ELSE leido_hasta END
                     WHERE id = ?",
                    params![
                        t.titulo, t.descripcion, marca(t.publico), marca(t.abierto), t.mensajes, t.ultimo_mensaje, t.sin_leer,
                        marca(cambio), self.sello(), marca(primera), t.mensajes, marca(primera), t.ultimo_mensaje, t.id
                    ],
                )?;
                if cambio {
                    novedades += 1;
                }
            }
            tx.execute("UPDATE comisiones SET foro_sin_leer = ? WHERE id = ?", params![sin_leer, comision_id])?;
            Ok(novedades)
        })
    }

    /// Guarda las prácticas de una comisión. Devuelve cuántas son nuevas o cambiaron de fechas, estado o nota.
    pub fn guardar_practicas(&self, comision_id: &str, practicas: &[Practica]) -> Resultado<i64> {
        self.escribir(|tx| {
            let primera = primera_lectura(tx, comision_id, "practicas_leidas_el")?;
            // Un solo momento para toda la lectura: una práctica que no cambió tiene visto_el igual a cambio_el.
            let momento = self.sello();
            let mut novedades = 0;
            for p in practicas {
                let actual = [&p.vencimiento, &p.entrega, &p.correccion, &p.estado, &p.nota];
                let guardada: Option<Vec<Option<String>>> = tx
                    .query_row(
                        &format!("SELECT {} FROM practicas WHERE comision_id = ? AND id = ?", ESTADO_DE_LA_PRACTICA.join(", ")),
                        [comision_id, p.id.as_str()],
                        |f| (0..ESTADO_DE_LA_PRACTICA.len()).map(|i| f.get(i)).collect(),
                    )
                    .optional()?;
                let Some(guardada) = guardada else {
                    // En la primera lectura el detalle cuenta como visto, igual que lo demás.
                    let detalle = primera.then(|| format!("{}|{}", p.entrega.as_deref().unwrap_or(""), p.correccion.as_deref().unwrap_or("")));
                    tx.execute(
                        "INSERT INTO practicas (comision_id, id, nombre, unidad, tipo, vencimiento, entrega, correccion, estado, nota,
                           previo, visto_el, cambio_el, detalle_de)
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                        params![
                            comision_id, p.id, p.nombre, p.unidad, p.tipo, p.vencimiento, p.entrega, p.correccion, p.estado, p.nota,
                            marca(primera), momento, momento, detalle
                        ],
                    )?;
                    if !primera {
                        novedades += 1;
                    }
                    continue;
                };

                // Igual que con los temas: después de volver a seguir la materia, lo que cambió es lo previo. El
                // detalle se abre igual (no marca nada como leído): el historial tiene que quedar al día para saber
                // si ya se volvió a entregar.
                let cambio = !primera && guardada.iter().zip(actual).any(|(antes, ahora)| antes != ahora);
                tx.execute(
                    "UPDATE practicas SET nombre = ?, unidad = ?, tipo = ?, vencimiento = ?, entrega = ?, correccion = ?, estado = ?,
                       nota = ?, cambio_el = CASE WHEN ? THEN ? ELSE cambio_el END
                     WHERE comision_id = ? AND id = ?",
                    params![
                        p.nombre, p.unidad, p.tipo, p.vencimiento, p.entrega, p.correccion, p.estado, p.nota, marca(cambio),
                        self.sello(), comision_id, p.id
                    ],
                )?;
                if cambio {
                    novedades += 1;
                }
            }
            tx.execute("UPDATE comisiones SET practicas_leidas_el = ? WHERE id = ?", params![self.sello(), comision_id])?;
            Ok(novedades)
        })
    }

    /// Deja el material de una comisión igual al de MIeL: actualiza lo que ya estaba, agrega lo nuevo y borra
    /// lo que ya no aparece. No es novedad: el aviso es "Material cargado", al terminar de bajarlo.
    pub fn guardar_material(&self, comision_id: &str, carpetas: &[CarpetaMaterial]) -> Resultado<i64> {
        self.escribir(|tx| {
            let momento = self.sello();
            let mut quedan = HashSet::new();
            let mut orden = 0i64;
            for carpeta in carpetas {
                for seccion in &carpeta.secciones {
                    for e in &seccion.elementos {
                        // Si MIeL repite un archivo en otra sección, queda en la primera.
                        if !quedan.insert(e.id.clone()) {
                            continue;
                        }
                        let tipo = serde_json::to_value(&e.tipo).ok().and_then(|t| t.as_str().map(str::to_string));
                        tx.execute(
                            "INSERT INTO material (comision_id, id, carpeta, carpeta_descripcion, seccion, seccion_descripcion, orden,
                               tipo, nombre, descripcion, lectura, subida, bytes, url, archivo, visto_el)
                             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                             ON CONFLICT (comision_id, id) DO UPDATE SET carpeta = excluded.carpeta,
                               carpeta_descripcion = excluded.carpeta_descripcion, seccion = excluded.seccion,
                               seccion_descripcion = excluded.seccion_descripcion, orden = excluded.orden, tipo = excluded.tipo,
                               nombre = excluded.nombre, descripcion = excluded.descripcion, lectura = excluded.lectura,
                               subida = excluded.subida, bytes = excluded.bytes, url = excluded.url, archivo = excluded.archivo",
                            params![
                                comision_id, e.id, carpeta.nombre, carpeta.descripcion, seccion.nombre, seccion.descripcion, orden,
                                tipo, e.nombre, e.descripcion, e.lectura, e.subida, e.bytes, e.url, e.archivo, momento
                            ],
                        )?;
                        orden += 1;
                    }
                }
            }
            // Igual que con las comisiones: una lista vacía puede ser un problema pasajero de MIeL.
            if !quedan.is_empty() {
                for id in ids(tx, "SELECT id FROM material WHERE comision_id = ?", [comision_id])? {
                    if !quedan.contains(&id) {
                        tx.execute("DELETE FROM material WHERE comision_id = ? AND id = ?", [comision_id, id.as_str()])?;
                    }
                }
            }
            tx.execute("UPDATE comisiones SET material_leido_el = ? WHERE id = ?", params![momento, comision_id])?;
            Ok(0)
        })
    }

    /// Guarda los eventos de las comisiones seguidas y los del calendario personal, y borra los que ya no
    /// aparecen: un evento que cambió de fecha o se canceló no queda repetido. Devuelve cuántos son novedad.
    pub fn guardar_eventos(&self, eventos: &[Evento]) -> Resultado<i64> {
        self.escribir(|tx| {
            let primera = ajuste(tx, CALENDARIO_LEIDO_EL)?.is_none();
            let seguidas: HashSet<String> = ids(tx, "SELECT id FROM comisiones WHERE seguida = 1", [])?.into_iter().collect();
            let mut quedan = HashSet::new();
            let mut novedades = 0;
            for e in eventos {
                if e.comision_id.as_ref().is_some_and(|id| !seguidas.contains(id)) {
                    continue;
                }
                let guardado: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM eventos WHERE fecha = ? AND curso = ? AND nombre = ?",
                        [&e.fecha, &e.curso, &e.nombre],
                        |f| f.get(0),
                    )
                    .optional()?;
                if let Some(id) = guardado {
                    tx.execute("UPDATE eventos SET lugar = ?, horario = ? WHERE id = ?", params![e.lugar, e.horario, id])?;
                    quedan.insert(id);
                    continue;
                }
                tx.execute(
                    "INSERT INTO eventos (comision_id, fecha, curso, nombre, lugar, horario, previo, visto_el)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    params![e.comision_id, e.fecha, e.curso, e.nombre, e.lugar, e.horario, marca(primera), self.sello()],
                )?;
                quedan.insert(tx.last_insert_rowid());
                if !primera {
                    novedades += 1;
                }
            }
            let todos: Vec<i64> = tx.prepare("SELECT id FROM eventos")?.query_map([], |f| f.get(0))?.collect::<rusqlite::Result<_>>()?;
            for id in todos {
                if !quedan.contains(&id) {
                    tx.execute("DELETE FROM eventos WHERE id = ?", [id])?;
                }
            }
            anotar_ajuste(tx, CALENDARIO_LEIDO_EL, &self.sello())?;
            Ok(novedades)
        })
    }

    /// Mensajes por abrir de una comisión, del más nuevo al más viejo: los nuevos, o los de lo previo.
    pub fn mensajes_pendientes(&self, comision_id: &str, limite: i64, saltear: &[String], previo: bool) -> Resultado<Vec<String>> {
        let consulta = format!(
            "SELECT id FROM mensajes WHERE comision_id = ? AND previo = {} AND texto IS NULL {} {}
             ORDER BY fecha DESC, id DESC LIMIT ?",
            marca(previo),
            if previo { "AND fecha >= ?" } else { "" },
            fuera_de(saltear),
        );
        self.pendientes(&consulta, comision_id, limite, saltear, previo)
    }

    /// Guarda el texto de un mensaje abierto. Abrirlo lo marcó como leído en MIeL, y `leido` refleja siempre
    /// lo que dice MIeL. Si la persona ya lo vio en Colmena es otra cosa: la interfaz lo deduce de
    /// `visto_el` (cuándo llegó a la app), nunca de `leido`.
    pub fn guardar_mensaje(&self, comision_id: &str, mensaje: &MensajeCompleto) -> Resultado<i64> {
        self.escribir(|tx| {
            let leido: Option<i64> = tx.query_row("SELECT leido FROM mensajes WHERE id = ?", [&mensaje.id], |f| f.get(0)).optional()?;
            let Some(leido) = leido else { return Ok(0) };
            tx.execute("UPDATE mensajes SET rol = ?, texto = ?, leido = 1 WHERE id = ?", params![mensaje.rol, mensaje.texto, mensaje.id])?;
            // El contador de la página principal baja en uno: se descuenta para no volver a entrar a la bandeja
            // en la próxima vuelta solo por eso.
            if leido == 0 {
                tx.execute("UPDATE comisiones SET mensajes_sin_leer = MAX(mensajes_sin_leer - 1, 0) WHERE id = ?", [comision_id])?;
            }
            Ok(0)
        })
    }

    /// Prácticas cuyo detalle hay que abrir: las que cambiaron de entrega o corrección, o de lo previo, las
    /// entregadas o corregidas que todavía no se abrieron.
    pub fn practicas_pendientes(&self, comision_id: &str, limite: i64, saltear: &[String], previo: bool) -> Resultado<Vec<String>> {
        // Lo previo entregado o corregido se abre una vez: su historial queda guardado.
        let cuales = if previo {
            "previo = 1 AND NOT EXISTS (SELECT 1 FROM practica_historial h WHERE h.comision_id = practicas.comision_id
               AND h.practica_id = practicas.id)"
                .to_string()
        } else {
            format!("detalle_de IS NOT {CLAVE_DEL_DETALLE}")
        };
        let consulta = format!(
            "SELECT id FROM practicas
             WHERE comision_id = ? AND (entrega IS NOT NULL OR correccion IS NOT NULL) AND {cuales}
               {} {}
             ORDER BY cambio_el DESC LIMIT ?",
            if previo { "AND COALESCE(correccion, entrega) >= ?" } else { "" },
            fuera_de(saltear),
        );
        self.pendientes(&consulta, comision_id, limite, saltear, previo)
    }

    /// Guarda el historial de una práctica. Devuelve cuántas entregas o correcciones son nuevas.
    pub fn guardar_practica(&self, comision_id: &str, practica_id: &str, historial: &[PasoHistorial]) -> Resultado<i64> {
        self.escribir(|tx| {
            let practica: Option<(i64, String, String)> = tx
                .query_row(
                    "SELECT previo, visto_el, cambio_el FROM practicas WHERE comision_id = ? AND id = ?",
                    [comision_id, practica_id],
                    |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
                )
                .optional()?;
            let Some((previo, visto_el, cambio_el)) = practica else { return Ok(0) };
            let sin_historial =
                !existe(tx, "SELECT 1 FROM practica_historial WHERE comision_id = ? AND practica_id = ?", [comision_id, practica_id])?;
            // Abrir por primera vez una práctica de lo previo que no cambió desde entonces: su historial tampoco
            // es novedad.
            let primera_de_lo_previo = previo == 1 && cambio_el == visto_el && sin_historial;
            let mut novedades = 0;
            for paso in historial {
                let (tipo, fecha) = match paso {
                    PasoHistorial::Entrega { fecha, .. } => ("entrega", fecha),
                    PasoHistorial::Correccion { fecha, .. } => ("correccion", fecha),
                };
                let ya_estaba = existe(
                    tx,
                    "SELECT 1 FROM practica_historial WHERE comision_id = ? AND practica_id = ? AND tipo = ? AND fecha = ?",
                    [comision_id, practica_id, tipo, fecha.as_str()],
                )?;
                if !primera_de_lo_previo && !ya_estaba {
                    novedades += 1;
                }
                let (numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector) = match paso {
                    PasoHistorial::Entrega { numero, archivo, grupo, mensaje, .. } => {
                        (*numero, archivo.clone(), grupo.clone(), mensaje.clone(), None, None, None, None)
                    }
                    PasoHistorial::Correccion { estado, nota, observaciones, corrector, .. } => {
                        (None, None, None, None, estado.clone(), nota.clone(), observaciones.clone(), corrector.clone())
                    }
                };
                tx.execute(
                    "INSERT INTO practica_historial (comision_id, practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado,
                       nota, observaciones, corrector, visto_el)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                     ON CONFLICT DO UPDATE SET numero = excluded.numero, archivo = excluded.archivo, grupo = excluded.grupo,
                       mensaje = excluded.mensaje, estado = excluded.estado, nota = excluded.nota,
                       observaciones = excluded.observaciones, corrector = excluded.corrector",
                    params![
                        comision_id, practica_id, tipo, fecha, numero, archivo, grupo, mensaje, estado, nota, observaciones, corrector,
                        self.sello()
                    ],
                )?;
            }
            tx.execute(
                &format!("UPDATE practicas SET detalle_de = {CLAVE_DEL_DETALLE} WHERE comision_id = ? AND id = ?"),
                [comision_id, practica_id],
            )?;
            Ok(novedades)
        })
    }

    /// Temas por abrir de una comisión: los que tienen mensajes nuevos, o de lo previo, los que nunca se abrieron.
    pub fn temas_pendientes(&self, comision_id: &str, limite: i64, saltear: &[String], previo: bool) -> Resultado<Vec<String>> {
        let cuales = if previo { "previo = 1 AND abierto_el IS NULL" } else { "(leido_mensajes IS NULL OR leido_mensajes <> mensajes)" };
        let consulta = format!(
            "SELECT id FROM foro_temas
             WHERE comision_id = ? AND mensajes > 0 AND {cuales} {} {}
             ORDER BY ultimo_mensaje DESC LIMIT ?",
            if previo { "AND ultimo_mensaje >= ?" } else { "" },
            fuera_de(saltear),
        );
        self.pendientes(&consulta, comision_id, limite, saltear, previo)
    }

    /// Guarda las publicaciones de docentes de un tema abierto. Las de alumnos no se guardan.
    pub fn guardar_publicaciones(&self, comision_id: &str, tema_id: &str, publicaciones: &[PublicacionForo]) -> Resultado<i64> {
        self.escribir(|tx| {
            type Tema = (i64, Option<String>, i64, Option<String>, Option<i64>, i64);
            let tema: Option<Tema> = tx
                .query_row(
                    "SELECT sin_leer, leido_hasta, previo, abierto_el, leido_mensajes, mensajes FROM foro_temas WHERE id = ?",
                    [tema_id],
                    |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?, f.get(5)?)),
                )
                .optional()?;
            let Some((sin_leer, leido_hasta, previo, abierto_el, leido_mensajes, mensajes)) = tema else { return Ok(0) };
            // Un tema de lo previo que se abre por primera vez sin mensajes nuevos desde entonces: todo es lo previo.
            let todo_previo = previo == 1 && abierto_el.is_none() && leido_mensajes == Some(mensajes);
            let mut novedades = 0;
            for p in publicaciones {
                if !es_docente(&p.rol) || existe(tx, "SELECT 1 FROM foro_publicaciones WHERE id = ?", [&p.id])? {
                    continue;
                }
                // Lo que ya estaba cuando la app dio el tema por leído es lo previo: se guarda, pero no es novedad.
                let es_previa = todo_previo || leido_hasta.as_ref().is_some_and(|hasta| p.fecha <= *hasta);
                tx.execute(
                    "INSERT INTO foro_publicaciones (id, tema_id, hilo_id, autor, rol, fecha, texto, visto_el, previo)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![p.id, tema_id, p.hilo_id, p.autor, p.rol, p.fecha, p.texto, self.sello(), marca(es_previa)],
                )?;
                if !es_previa {
                    novedades += 1;
                }
            }
            tx.execute(
                "UPDATE foro_temas SET leido_mensajes = mensajes, leido_hasta = ultimo_mensaje, sin_leer = 0, abierto_el = ? WHERE id = ?",
                params![self.sello(), tema_id],
            )?;
            // Lo que tenía sin leer ese tema deja de figurar en el contador de la página principal.
            tx.execute("UPDATE comisiones SET foro_sin_leer = MAX(foro_sin_leer - ?, 0) WHERE id = ?", params![sin_leer, comision_id])?;
            Ok(novedades)
        })
    }

    /// Una fecha ilegible equivale a no haber revisado nunca: se hace la revisión completa.
    pub fn ultima_revision_completa(&self) -> Option<DateTime<FixedOffset>> {
        let guardada = self.base.lock().unwrap().ajuste(ULTIMA_REVISION_COMPLETA).ok()??;
        DateTime::parse_from_rfc3339(&guardada).ok()
    }

    pub fn anotar_revision_completa(&self, momento: DateTime<FixedOffset>) -> Resultado<()> {
        self.escribir(|tx| anotar_ajuste(tx, ULTIMA_REVISION_COMPLETA, &iso(momento)))
    }

    fn escribir<T>(&self, cambio: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Resultado<T> {
        self.base.lock().unwrap().escribir(cambio)
    }

    fn sello(&self) -> String {
        iso((self.reloj)())
    }

    /// Para lo previo, el día local desde el que se abre (`aaaa-mm-dd`).
    fn previo_desde(&self) -> String {
        ((self.reloj)() - Duration::days(DIAS_DE_LO_PREVIO)).with_timezone(&Local).format("%Y-%m-%d").to_string()
    }

    fn pendientes(&self, consulta: &str, comision_id: &str, limite: i64, saltear: &[String], previo: bool) -> Resultado<Vec<String>> {
        if limite <= 0 {
            return Ok(vec![]);
        }
        let mut valores = vec![Dato::Text(comision_id.to_string())];
        if previo {
            valores.push(Dato::Text(self.previo_desde()));
        }
        valores.extend(saltear.iter().map(|id| Dato::Text(id.clone())));
        valores.push(Dato::Integer(limite));
        let base = self.base.lock().unwrap();
        Ok(ids(base.conexion(), consulta, params_from_iter(valores))?)
    }
}

/// ¿Es la primera vez que se lee esta sección de la comisión? Lo que haya no cuenta como novedad.
fn primera_lectura(tx: &Transaction, comision_id: &str, columna: &str) -> rusqlite::Result<bool> {
    tx.query_row(&format!("SELECT {columna} IS NULL FROM comisiones WHERE id = ?"), [comision_id], |f| f.get(0))
        .optional()?
        .ok_or_else(|| {
            let codigo = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_NOTFOUND);
            rusqlite::Error::SqliteFailure(codigo, Some(format!("La comisión {comision_id} no está guardada")))
        })
}

fn ids(conexion: &rusqlite::Connection, consulta: &str, valores: impl rusqlite::Params) -> rusqlite::Result<Vec<String>> {
    conexion.prepare(consulta)?.query_map(valores, |f| f.get(0))?.collect()
}

fn existe(conexion: &rusqlite::Connection, consulta: &str, valores: impl rusqlite::Params) -> rusqlite::Result<bool> {
    conexion.query_row(consulta, valores, |_| Ok(())).optional().map(|fila| fila.is_some())
}

fn ajuste(conexion: &rusqlite::Connection, clave: &str) -> rusqlite::Result<Option<String>> {
    conexion.query_row("SELECT valor FROM ajustes WHERE clave = ?", [clave], |f| f.get(0)).optional()
}

fn anotar_ajuste(tx: &Transaction, clave: &str, valor: &str) -> rusqlite::Result<()> {
    tx.execute("INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?, ?)", [clave, valor]).map(|_| ())
}

/// `AND id NOT IN (?, ?…)` para los ids de `saltear`; vacío si no hay ninguno.
fn fuera_de(saltear: &[String]) -> String {
    if saltear.is_empty() {
        return String::new();
    }
    format!("AND id NOT IN ({})", vec!["?"; saltear.len()].join(", "))
}

/// Las materias de la carrera tienen un código numérico. Las que no, como Tutorías, quedan sin seguir hasta
/// que el usuario las active.
fn es_de_la_carrera(comision: &Comision) -> bool {
    !comision.codigo.is_empty() && comision.codigo.bytes().all(|b| b.is_ascii_digit())
}

fn marca(valor: bool) -> i64 {
    i64::from(valor)
}

#[cfg(test)]
mod tests;
