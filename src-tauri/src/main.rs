// Sin la consola de Windows atrás de la ventana, salvo en desarrollo.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Colmena (Rust): la misma interfaz de `src/renderer`, con la lógica en Rust. Convive con la app
//! de Electron: tiene su propia carpeta de datos, no le pide nada a MIeL y muestra los datos de la
//! de Electron (el modo espejo). En desarrollo, con `npm run dev:rust`, entra al MIeL falso con su
//! propia sesión (el modo pruebas).

mod actualizaciones;
mod apertura;
mod archivo_protegido;
mod avisos;
mod base;
mod chrome;
mod calendario;
mod ciclo;
mod cifrado;
mod cliente;
mod credenciales;
mod cuenta;
mod entorno;
mod entregas;
mod escritorio;
mod escritura;
mod espejo;
mod freno;
mod guardado;
mod horarios;
mod materias;
mod material;
mod mudanza;
#[allow(dead_code)] // Las lecturas de entregas y de mensajes enviados van con sus partes; la vuelta usa el resto.
mod paginas;
mod panel;
#[cfg(test)]
mod paridad;
mod propia;
mod recordatorios;
mod registro;
mod servicio_de_sesion;
mod sesion;
mod sesion_frenada;
mod subida;
mod tema;
mod vigia;
mod vuelta;

use std::sync::Arc;

use chrono::{DateTime, FixedOffset};
use rusqlite::Connection;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use actualizaciones::en_la_app::ActualizadorDeTauri;
use actualizaciones::{ActualizacionesDeLaApp, EstadoDeActualizacion};
use calendario::servicio::EstadoDelCalendario;
use ciclo::EstadoDeLaSincronizacion;
use credenciales::Sitio;
use entregas::{datos, ArchivoElegido, ResultadoDeEntrega};
use espejo::{ErrorDeEspejo, Espejo};
use freno::{EstadoDelFreno, Freno};
use material::abrir::{self, Apertura};
use material::pantalla;
use material::textos::{self, PdfSinTexto, MAX_TEXTO};
use mudanza::Mudanza;
use entorno::Entorno;
use propia::Propia;
use servicio_de_sesion::EstadoDeSesion;

/// La carpeta de datos, junto a la de la app de Electron ("Colmena") y separada de ella.
const CARPETA_DE_DATOS: &str = "Colmena (Rust)";

/// La carpeta del modo pruebas, aparte de la de siempre, como "(pruebas)" en la app de Electron.
const CARPETA_DE_PRUEBAS: &str = "Colmena (Rust) (pruebas)";

/// El largo máximo del usuario y la contraseña que llegan de la ventana, como en Electron.
const LARGO_MAXIMO: usize = 256;

/// Lo que avisa a la ventana que se dejó de mirar (se escondió, se minimizó, se bloqueó o se suspendió la PC):
/// una entrega en la cuenta para deshacer se cancela.
const VENTANA_LEJOS: &str = "entregas:windowAway";

/// Al arrancar con Windows la app abre junto al reloj, sin mostrar la ventana, como en Electron.
const OCULTA: &str = "--oculta";

/// Deja el recorrido por visto: quien ya usaba la Colmena de Electron no lo tiene que ver de nuevo. La clave es la de
/// `src/renderer/src/tour.ts`.
const RECORRIDO_VISTO: &str = "localStorage.setItem('colmena:recorrido-visto', '1')";

/// La carpeta de la app de Electron que se muestra. En desarrollo, la de `npm run dev:fake`, para no
/// mezclarse con la cuenta real.
const CARPETA_DE_ELECTRON: &str = if cfg!(debug_assertions) { "Colmena (pruebas)" } else { "Colmena" };

/// Las versiones nuevas de Colmena (Rust). En los dos modos: el instalador está en modo espejo.
type Actualizaciones = Arc<ActualizacionesDeLaApp<ActualizadorDeTauri>>;

/// De dónde salen los datos que muestra la ventana.
enum Modo {
    /// Los de la Colmena de Electron, sin pedirle nada a MIeL.
    Espejo(Espejo),
    /// Los propios, con los sitios de `Entorno`.
    Propia(Propia),
}

impl Modo {
    /// La app propia. En modo espejo la sesión es la de Electron: no se puede tocar.
    fn propia(&self) -> Result<&Propia, String> {
        match self {
            Modo::Propia(propia) => Ok(propia),
            Modo::Espejo(_) => Err("En modo espejo, la sesión es la de la Colmena de Electron".to_string()),
        }
    }
}

/// En modo espejo, la de la Colmena de Electron. Los comandos del espejo leen y desencriptan la base
/// entera: con `async` corren fuera del hilo de la ventana y no la traban.
#[tauri::command(async)]
fn auth_get_state(modo: State<Modo>) -> Value {
    match modo.inner() {
        Modo::Espejo(espejo) => espejo::estado_de_la_sesion(espejo),
        Modo::Propia(propia) => serde_json::to_value(propia.servicio.estado()).unwrap_or_default(),
    }
}

/// Lo que llega de la ventana se revisa antes de usarlo: el usuario y la contraseña no vacíos y no
/// más largos que en Electron (que cuenta en UTF-16), y el MIeL, uno de los dos.
fn validar_ingreso(usuario: &str, clave: &str, sitio: &str) -> Result<Sitio, String> {
    let campo_valido = |campo: &str| !campo.is_empty() && campo.encode_utf16().count() <= LARGO_MAXIMO;
    if !campo_valido(usuario) || !campo_valido(clave) {
        return Err("Usuario o contraseña inválidos".to_string());
    }
    match sitio {
        "miel" => Ok(Sitio::Miel),
        "ingreso" => Ok(Sitio::Ingreso),
        _ => Err("MIeL inválido".to_string()),
    }
}

#[tauri::command]
async fn auth_sign_in(usuario: String, clave: String, sitio: String, modo: State<'_, Modo>) -> Result<EstadoDeSesion, String> {
    let sitio = validar_ingreso(&usuario, &clave, &sitio)?;
    Ok(modo.propia()?.servicio.entrar(usuario.trim().to_string(), clave, sitio).await)
}

#[tauri::command]
async fn auth_sign_out(modo: State<'_, Modo>) -> Result<EstadoDeSesion, String> {
    let propia = modo.propia()?;
    // Se corta la sincronización y se espera la vuelta en curso antes de borrar los datos de la cuenta.
    propia.ciclo.detener().await;
    Ok(propia.servicio.salir().await)
}

#[tauri::command]
fn sync_get_state(modo: State<Modo>) -> Result<EstadoDeLaSincronizacion, String> {
    Ok(modo.propia()?.ciclo.estado())
}

/// La vuelta que pide el usuario con "Sincronizar ahora".
#[tauri::command]
async fn sync_now(modo: State<'_, Modo>) -> Result<EstadoDeLaSincronizacion, String> {
    Ok(modo.propia()?.ciclo.sincronizar_ahora().await)
}

#[tauri::command]
async fn auth_retry(modo: State<'_, Modo>) -> Result<EstadoDeSesion, String> {
    Ok(modo.propia()?.servicio.retomar().await)
}

#[tauri::command]
fn brake_get_state(modo: State<Modo>) -> Result<EstadoDelFreno, String> {
    Ok(modo.propia()?.freno.lock().unwrap().estado())
}

#[tauri::command]
fn brake_stop(modo: State<Modo>) -> Result<EstadoDelFreno, String> {
    let mut freno = modo.propia()?.freno.lock().unwrap();
    freno.frenar("Lo detuviste con \"Detener todo\".".to_string(), None);
    Ok(freno.estado())
}

#[tauri::command]
fn brake_resume(modo: State<Modo>) -> Result<EstadoDelFreno, String> {
    let mut freno = modo.propia()?.freno.lock().unwrap();
    freno.reanudar();
    Ok(freno.estado())
}

/// Lee de la base del modo: la de la Colmena de Electron o la propia. Los errores le llegan a la
/// interfaz como texto.
fn con_la_base<T>(modo: &Modo, leer: impl FnOnce(&Connection) -> Result<T, ErrorDeEspejo>) -> Result<T, String> {
    match modo {
        Modo::Espejo(espejo) => espejo.base().and_then(|base| leer(&base)).map_err(|err| err.mensaje().to_string()),
        Modo::Propia(propia) => {
            leer(propia.base.lock().unwrap().conexion()).map_err(|_| "No se pudo leer la base de datos".to_string())
        }
    }
}

fn ahora() -> DateTime<FixedOffset> {
    chrono::Local::now().fixed_offset()
}

/// El panel, con los datos de la Colmena de Electron.
#[tauri::command(async)]
fn panel_get(modo: State<Modo>) -> Result<panel::Panel, String> {
    leer_el_panel(&modo)
}

fn leer_el_panel(modo: &Modo) -> Result<panel::Panel, String> {
    con_la_base(modo, |base| {
        let cerrada_el = espejo::ajuste(base, panel::CERRADA_EL)?;
        panel::leer(base, ahora(), cerrada_el.as_deref()).map_err(|_| ErrorDeEspejo::Ilegible)
    })
}

/// Un cambio de la persona en un recordatorio, como `act` de `PanelService` y `RemindersService`: se
/// guarda y se avisa a la ventana para que vuelva a pedir los datos. En modo espejo no se cambia nada.
fn cambiar_recordatorio<T>(
    app: &AppHandle,
    modo: &Modo,
    cambio: impl FnOnce(&recordatorios::Recordatorios) -> Result<T, base::ErrorDeBase>,
) -> Result<T, String> {
    let resultado = cambio(&modo.propia()?.recordatorios).map_err(|err| err.to_string())?;
    let _ = app.emit("panel:changed", ());
    Ok(resultado)
}

// Confirmar, descartar y las prórrogas se usan desde el panel: devuelven el panel nuevo.

#[tauri::command(async)]
fn reminder_confirm(id: i64, app: AppHandle, modo: State<Modo>) -> Result<panel::Panel, String> {
    let id = recordatorios::id_valido(id)?;
    cambiar_recordatorio(&app, &modo, |r| r.confirmar(id))?;
    leer_el_panel(&modo)
}

#[tauri::command(async)]
fn reminder_discard(id: i64, app: AppHandle, modo: State<Modo>) -> Result<panel::Panel, String> {
    let id = recordatorios::id_valido(id)?;
    cambiar_recordatorio(&app, &modo, |r| r.descartar(id))?;
    leer_el_panel(&modo)
}

#[tauri::command(async)]
fn reminder_accept_change(id: i64, app: AppHandle, modo: State<Modo>) -> Result<panel::Panel, String> {
    let id = recordatorios::id_valido(id)?;
    cambiar_recordatorio(&app, &modo, |r| r.aceptar_la_propuesta(id))?;
    leer_el_panel(&modo)
}

#[tauri::command(async)]
fn reminder_reject_change(id: i64, app: AppHandle, modo: State<Modo>) -> Result<panel::Panel, String> {
    let id = recordatorios::id_valido(id)?;
    cambiar_recordatorio(&app, &modo, |r| r.rechazar_la_propuesta(id))?;
    leer_el_panel(&modo)
}

/// "Lo entregó otro compañero".
#[tauri::command(async)]
fn reminder_mark_delivered(id: i64, app: AppHandle, modo: State<Modo>) -> Result<(), String> {
    let id = recordatorios::id_valido(id)?;
    cambiar_recordatorio(&app, &modo, |r| r.marcar_entregado(id))
}

/// "Volver a activar" uno descartado o dado por entregado por error.
#[tauri::command(async)]
fn reminder_restore(id: i64, app: AppHandle, modo: State<Modo>) -> Result<(), String> {
    let id = recordatorios::id_valido(id)?;
    cambiar_recordatorio(&app, &modo, |r| r.reactivar(id))
}

#[tauri::command(async)]
fn reminder_edit(id: i64, datos: Value, app: AppHandle, modo: State<Modo>) -> Result<(), String> {
    let (id, datos) = (recordatorios::id_valido(id)?, recordatorios::datos_validos(&datos)?);
    cambiar_recordatorio(&app, &modo, |r| r.editar(id, &datos.cambios()))
}

#[tauri::command(async)]
fn reminder_create(datos: Value, app: AppHandle, modo: State<Modo>) -> Result<(), String> {
    let datos = recordatorios::datos_validos(&datos)?;
    cambiar_recordatorio(&app, &modo, |r| r.crear_a_mano(&datos.nuevo()).map(|_| ()))
}

#[tauri::command(async)]
fn materias_list(modo: State<Modo>) -> Result<Vec<materias::Resumen>, String> {
    con_la_base(&modo, |base| materias::lista(base, ahora()).map_err(|_| ErrorDeEspejo::Ilegible))
}

/// `None` si la materia ya no está en MIeL.
#[tauri::command(async)]
fn materias_get(id: String, modo: State<Modo>) -> Result<Option<materias::Detalle>, String> {
    if !materias::es_id_de_miel(&id) {
        return Err("Materia inválida".to_string());
    }
    con_la_base(&modo, |base| materias::detalle(base, ahora(), &id).map_err(|_| ErrorDeEspejo::Ilegible))
}

/// Sigue o deja de seguir una materia, y devuelve la lista nueva.
#[tauri::command(async)]
fn materias_follow(id: String, seguida: bool, app: AppHandle, modo: State<Modo>) -> Result<Vec<materias::Resumen>, String> {
    if !materias::es_id_de_miel(&id) {
        return Err("Materia inválida".to_string());
    }
    materias::seguir(&mut modo.propia()?.base.lock().unwrap(), &id, seguida).map_err(|err| {
        eprintln!("No se pudo cambiar si se sigue una materia: {err}");
        "No se pudo guardar el cambio".to_string()
    })?;
    let _ = app.emit("materias:changed", ());
    materias_list(modo)
}

/// "Ver en MIeL": abre en el navegador una página de MIeL, y ninguna otra dirección.
#[tauri::command(async)]
fn miel_open(path: String, modo: State<Modo>) -> Result<(), String> {
    use material::abrir::Escritorio;
    if !materias::es_ruta_de_miel(&path) {
        return Err("Enlace inválido".to_string());
    }
    material::en_la_app::EscritorioDeWindows.abrir_en_el_navegador(&format!("{}{path}", modo.propia()?.miel.leer()))
}

#[tauri::command(async)]
fn reminder_list(modo: State<Modo>) -> Result<Vec<recordatorios::Recordatorio>, String> {
    con_la_base(&modo, |base| recordatorios::recordatorios(base).map_err(|_| ErrorDeEspejo::Ilegible))
}

#[tauri::command(async)]
fn notifications_list(modo: State<Modo>) -> Result<Vec<recordatorios::Notificacion>, String> {
    con_la_base(&modo, |base| recordatorios::notificaciones(base).map_err(|_| ErrorDeEspejo::Ilegible))
}

/// Marca todo el historial como leído y lo devuelve.
#[tauri::command]
fn notifications_mark_all_read(app: AppHandle, modo: State<Modo>) -> Result<Vec<recordatorios::Notificacion>, String> {
    let propia = modo.propia()?;
    let mut base = propia.base.lock().unwrap();
    avisos::marcar_todo_leido(&mut base, chrono::Local::now()).map_err(|err| err.to_string())?;
    let _ = app.emit("notifications:changed", ());
    recordatorios::notificaciones(base.conexion()).map_err(|_| "No se pudo leer la base de datos".to_string())
}

#[tauri::command(async)]
fn notifications_unread(modo: State<Modo>) -> Result<i64, String> {
    con_la_base(&modo, |base| recordatorios::sin_leer(base).map_err(|_| ErrorDeEspejo::Ilegible))
}

/// Google Calendar desde Cuenta. En modo espejo no se puede conectar: la cuenta de Google es la de Electron.
#[tauri::command(async)]
fn calendar_get_state(modo: State<Modo>) -> EstadoDelCalendario {
    match modo.inner() {
        Modo::Propia(propia) => propia.calendario.estado(),
        Modo::Espejo(_) => EstadoDelCalendario::Unavailable,
    }
}

/// Abre el navegador para autorizar y espera la respuesta. Ningún comando del calendario trae datos de la ventana.
#[tauri::command]
async fn calendar_connect(modo: State<'_, Modo>) -> Result<(), String> {
    modo.propia()?.calendario.conectar().await;
    Ok(())
}

#[tauri::command(async)]
fn calendar_cancel(modo: State<Modo>) -> Result<(), String> {
    modo.propia()?.calendario.cancelar();
    Ok(())
}

/// Borra el calendario "Colmena" de Google y el permiso.
#[tauri::command]
async fn calendar_disconnect(modo: State<'_, Modo>) -> Result<(), String> {
    modo.propia()?.calendario.desconectar().await;
    Ok(())
}

/// "Ya lo borré": el calendario que quedó en Google se borró a mano.
#[tauri::command]
async fn calendar_dismiss(modo: State<'_, Modo>) -> Result<(), String> {
    modo.propia()?.calendario.descartar().await;
    Ok(())
}

/// Abre Google Calendar en el navegador, para borrar a mano el calendario que quedó.
#[tauri::command(async)]
fn calendar_open_google(modo: State<Modo>) -> Result<(), String> {
    use material::abrir::Escritorio;
    material::en_la_app::EscritorioDeWindows.abrir_en_el_navegador(modo.propia()?.pagina_de_google.as_deref().ok_or("Google Calendar no está disponible")?)
}

/// Un número de MIeL que llega de la ventana para el material.
fn id_del_material(valor: &Value) -> Result<String, String> {
    valor.as_str().filter(|id| materias::es_id_de_miel(id)).map(str::to_string).ok_or_else(|| "Material inválido".to_string())
}

/// El material de una materia, o `None` si ya no está en MIeL.
#[tauri::command(async)]
fn material_get(comision_id: Value, modo: State<Modo>) -> Result<Option<pantalla::MaterialDeMateria>, String> {
    let comision_id = id_del_material(&comision_id)?;
    modo.propia()?.pantalla_del_material.materia(&comision_id).map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn material_search(busqueda: Value, modo: State<Modo>) -> Result<Vec<pantalla::ResultadoDeBusqueda>, String> {
    let busqueda = pantalla::busqueda_valida(&busqueda)?;
    modo.propia()?.pantalla_del_material.buscar(&busqueda).map_err(|err| err.to_string())
}

#[tauri::command(async)]
fn material_progress(modo: State<Modo>) -> Result<pantalla::Progreso, String> {
    modo.propia()?.pantalla_del_material.progreso().map_err(|err| err.to_string())
}

/// Si es un archivo sin bajar, lo baja antes de abrirlo.
#[tauri::command]
async fn material_open(comision_id: Value, id: Value, modo: State<'_, Modo>) -> Result<Apertura, String> {
    let (comision_id, id) = (id_del_material(&comision_id)?, id_del_material(&id)?);
    modo.propia()?.abridor_del_material.abrir(&comision_id, &id).await.map_err(|err| err.to_string())
}

/// "Abrir con Windows", desde el visor.
#[tauri::command(async)]
fn material_open_outside(comision_id: Value, id: Value, modo: State<Modo>) -> Result<(), String> {
    let (comision_id, id) = (id_del_material(&comision_id)?, id_del_material(&id)?);
    modo.propia()?.abridor_del_material.abrir_afuera(&comision_id, &id)
}

#[tauri::command(async)]
fn material_show_in_folder(comision_id: Value, id: Value, modo: State<Modo>) -> Result<(), String> {
    let (comision_id, id) = (id_del_material(&comision_id)?, id_del_material(&id)?);
    modo.propia()?.abridor_del_material.mostrar_en_la_carpeta(&comision_id, &id)
}

#[tauri::command(async)]
fn material_show_folder(comision_id: Value, modo: State<Modo>) -> Result<(), String> {
    modo.propia()?.abridor_del_material.mostrar_la_carpeta(&id_del_material(&comision_id)?)
}

/// "Bajar ahora": lo intenta aunque haya fallado.
#[tauri::command]
async fn material_download_now(comision_id: Value, id: Value, modo: State<'_, Modo>) -> Result<(), String> {
    let (comision_id, id) = (id_del_material(&comision_id)?, id_del_material(&id)?);
    modo.propia()?.bajada_del_material.bajar_ahora(&comision_id, &id).await.map_err(|corte| corte.to_string())
}

/// Los PDF bajados que no tienen su texto: la ventana lo saca con PDF.js y lo manda con `material_pdf_text_save`.
#[tauri::command(async)]
fn material_pdf_texts_pending(modo: State<Modo>) -> Result<Vec<PdfSinTexto>, String> {
    modo.propia()?.textos_del_material.sin_texto().map_err(|err| err.to_string())
}

/// El texto de un PDF, sacado por la ventana. Se guarda solo si sigue bajada esa versión.
#[tauri::command(async)]
fn material_pdf_text_save(comision_id: Value, id: Value, version: Value, texto: Value, modo: State<Modo>) -> Result<bool, String> {
    let (comision_id, id) = (id_del_material(&comision_id)?, id_del_material(&id)?);
    let version = version.as_str().filter(|v| textos::version_valida(v)).ok_or("Versión inválida")?;
    let texto = texto.as_str().filter(|t| t.len() <= MAX_TEXTO).ok_or("Texto inválido")?;
    modo.propia()?.textos_del_material.guardar(&comision_id, &id, version, texto)
}

/// Sirve al visor los PDF y las imágenes ya bajados.
fn servir_al_visor(app: &AppHandle, pedido: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    abrir::servir_al_visor(pedido, cfg!(debug_assertions), |comision_id, id| {
        app.try_state::<Modo>()?.inner().propia().ok()?.abridor_del_material.ruta_del_visor(comision_id, id)
    })
}

/// El formulario de entrega de una práctica, o `None` si MIeL no lo muestra.
#[tauri::command]
async fn entregas_form(comision_id: Value, practica_id: Value, modo: State<'_, Modo>) -> Result<Option<paginas::FormularioDeEntrega>, String> {
    let (comision_id, practica_id) = (datos::id_valido(&comision_id)?, datos::id_valido(&practica_id)?);
    let propia = modo.propia()?;
    let _prioridad = propia.servicio.con_prioridad();
    propia.entregas.formulario(&comision_id, &practica_id).await
}

/// El archivo llega entero como cuerpo del comando; el pedido, su nombre y la confirmación, como cabeceras.
#[tauri::command]
async fn entregas_send(request: tauri::ipc::Request<'_>, modo: State<'_, Modo>) -> Result<ResultadoDeEntrega, String> {
    let cabeceras = request.headers();
    let pedido = datos::pedido_valido(&datos::json_de_la_cabecera(cabeceras, "pedido", "Pedido inválido")?)?;
    let nombre = datos::nombre_valido(&datos::de_la_cabecera(cabeceras, "archivo", "Archivo inválido")?)?;
    let envio = datos::envio_valido(&datos::json_de_la_cabecera(cabeceras, "envio", "Envío inválido")?)?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("Archivo inválido".into()) };
    let archivo = ArchivoElegido { nombre, datos: datos::archivo_valido(bytes)? };
    let propia = modo.propia()?;
    let _prioridad = propia.servicio.con_prioridad();
    propia.entregas.enviar(pedido, archivo, envio).await
}

/// Los docentes a los que se les puede escribir en una comisión, leídos de MIeL en el momento.
#[tauri::command]
async fn mensajes_teachers(comision_id: Value, modo: State<'_, Modo>) -> Result<Vec<paginas::Docente>, String> {
    let comision_id = datos::id_valido(&comision_id)?;
    let propia = modo.propia()?;
    let _prioridad = propia.servicio.con_prioridad();
    propia.escritura.docentes(&comision_id).await
}

/// Responde un mensaje de la bandeja de entrada, a quien lo escribió, y lo busca en la bandeja de enviados. La misma
/// confirmación (`token`) sale una sola vez.
#[tauri::command]
async fn mensajes_reply(pedido: Value, token: Value, modo: State<'_, Modo>) -> Result<escritura::ResultadoDeMensaje, String> {
    let (pedido, token) = (escritura::datos::respuesta_valida(&pedido)?, escritura::datos::token_valido(&token)?);
    let propia = modo.propia()?;
    let _prioridad = propia.servicio.con_prioridad();
    propia.escritura.responder(pedido, token).await
}

/// Manda un mensaje nuevo a un docente o a todos los docentes de una comisión, como `mensajes_reply`.
#[tauri::command]
async fn mensajes_compose(pedido: Value, token: Value, modo: State<'_, Modo>) -> Result<escritura::ResultadoDeMensaje, String> {
    let (pedido, token) = (escritura::datos::mensaje_valido(&pedido)?, escritura::datos::token_valido(&token)?);
    let propia = modo.propia()?;
    let _prioridad = propia.servicio.con_prioridad();
    propia.escritura.redactar(pedido, token).await
}

#[tauri::command]
fn entregas_countdown(on: bool, modo: State<Modo>) -> Result<(), String> {
    modo.propia()?.entregas.cuenta(on);
    Ok(())
}

#[tauri::command]
fn entregas_get_simulation(modo: State<Modo>) -> Result<bool, String> {
    Ok(modo.propia()?.simulacion.prendida())
}

#[tauri::command]
fn entregas_set_simulation(on: bool, modo: State<Modo>) -> Result<bool, String> {
    modo.propia()?.simulacion.cambiar(on).map_err(|_| "No se pudo guardar el modo simulación".to_string())
}

#[tauri::command(async)]
fn updates_get_state(actualizaciones: State<Actualizaciones>) -> EstadoDeActualizacion {
    actualizaciones.estado()
}

/// "Buscar actualizaciones".
#[tauri::command]
async fn updates_check(actualizaciones: State<'_, Actualizaciones>) -> Result<EstadoDeActualizacion, ()> {
    Ok(actualizaciones.buscar().await)
}

/// "Actualizar": cierra la app como "Salir" (en modo pruebas, esperando la vuelta en curso) e instala la versión
/// nueva. Si sale bien, no vuelve.
#[tauri::command]
async fn updates_install(app: AppHandle, modo: State<'_, Modo>, actualizaciones: State<'_, Actualizaciones>) -> Result<bool, ()> {
    if !actualizaciones.se_puede_instalar() {
        return Ok(false);
    }
    if let Modo::Propia(propia) = modo.inner() {
        propia.al_salir(escritorio::ventana_a_la_vista(&app)).await;
    }
    let instalada = actualizaciones.instalar();
    if !instalada {
        // La sincronización ya quedó frenada: se sale igual, y la versión nueva se vuelve a bajar al abrir la app.
        let cuerpo = "Colmena se cerró. Volvé a abrirla: la versión nueva se baja de nuevo.";
        escritorio::aviso_de_windows(&app, "No se pudo instalar la actualización", cuerpo, None);
        app.exit(0);
    }
    Ok(instalada)
}

/// Busca versiones nuevas al abrir la app y una vez por día, avisa a la ventana cada cambio y, lista una, avisa en
/// Windows.
fn armar_las_actualizaciones(app: &AppHandle) -> Actualizaciones {
    let mirar = app.clone();
    // Ni durante una entrega ni mientras sale un mensaje.
    let entregando = move || matches!(mirar.state::<Modo>().inner(), Modo::Propia(propia) if propia.entregas.en_curso() || propia.escritura.en_curso());
    let version = app.package_info().version.to_string();
    let actualizaciones = Arc::new(ActualizacionesDeLaApp::new(ActualizadorDeTauri::de_la_app(app), version, Arc::new(chrono::Local::now), entregando));
    let avisar = app.clone();
    actualizaciones.al_cambiar(move |estado| {
        let _ = avisar.emit("updates:changed", estado);
    });
    let avisar = app.clone();
    actualizaciones.al_estar_lista(move |version| {
        let cuerpo = "Tocá \"Actualizar\" para instalarla, o se instala sola la próxima vez que salgas.";
        escritorio::aviso_de_windows(&avisar, &format!("Colmena {version} está lista"), cuerpo, None);
    });
    let corriendo = actualizaciones.clone();
    tauri::async_runtime::spawn(async move { corriendo.correr().await });
    actualizaciones
}

/// Con las dos Colmenas abiertas la cuenta tendría el doble de pedidos y de inicios de sesión: esta se detiene, y no sirve
/// reanudarla hasta que se cierre la otra.
fn frenar_por_electron(freno: &mut Freno) {
    if !matches!(freno.estado(), EstadoDelFreno::Frenado { .. }) {
        freno.frenar("Se abrió la Colmena de antes. Salí de ella desde su ícono junto al reloj y reanudá acá.".into(), None);
    }
}

/// Si la app arranca sin mostrar la ventana. Sin la bandeja (en modo espejo) no habría cómo abrirla: se muestra igual.
fn arranca_oculta(argumentos: impl IntoIterator<Item = String>, con_bandeja: bool) -> bool {
    con_bandeja && argumentos.into_iter().skip(1).any(|argumento| argumento == OCULTA)
}

fn main() {
    let mut contexto = tauri::generate_context!();
    // La app de desarrollo es otra: no la tapa una instalada abierta, ni comparte con ella lo que guarda la ventana.
    let entorno = Entorno::falso().or_else(Entorno::real);
    if entorno.as_ref().is_some_and(|e| !e.real) {
        contexto.config_mut().identifier.push_str(".pruebas");
    } else if cfg!(debug_assertions) {
        contexto.config_mut().identifier.push_str(".dev");
    }
    tauri::Builder::default()
        // Va primero: abrir Colmena de nuevo (por ejemplo, desde el menú Inicio) muestra la ventana que ya corre.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| escritorio::mostrar_la_ventana(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let datos = app.path().data_dir()?;
            let aviso = apertura::empezar(&app.path().app_local_data_dir()?);
            let mut mudanza = Mudanza::NoHaceFalta;
            match entorno {
                Some(entorno) => {
                    let (real, electron) = (entorno.real, datos.join(CARPETA_DE_ELECTRON));
                    let destino = datos.join(if real { CARPETA_DE_DATOS } else { CARPETA_DE_PRUEBAS });
                    if real || entorno::se_muda() {
                        let una_vez = || mudanza::mudar(&electron, &destino, |sitio| entorno.usar(sitio));
                        let mudar = mudanza::con_paciencia_al_empezar(una_vez, || std::thread::sleep(mudanza::ENTRE_MIRADAS));
                        match mudanza::insistir(mudar, escritorio::preguntar_por_la_mudanza) {
                            Some(hecha) => mudanza = hecha,
                            None => std::process::exit(apertura::SIN_ABRIR),
                        }
                    }
                    let propia = propia::armar(app.handle(), &destino, entorno)?;
                    if real {
                        let freno = propia.freno.clone();
                        mudanza::vigilar(electron, move || frenar_por_electron(&mut freno.lock().unwrap()));
                    }
                    app.manage(Modo::Propia(propia));
                }
                None => {
                    let electron = datos.join(CARPETA_DE_ELECTRON);
                    app.manage(Modo::Espejo(Espejo::new(electron.clone())));
                    let archivos = vec![electron.join("datos.db"), electron.join("credenciales.bin")];
                    vigia::vigilar(app.handle().clone(), Espejo::new(electron), archivos);
                }
            }
            let carpeta = datos.join(CARPETA_DE_DATOS);
            let archivo_del_tema = carpeta.join("tema.txt");
            let modo = tema::guardado(&archivo_del_tema);
            app.manage(tema::ArchivoDelTema(archivo_del_tema));
            // El modo va solo en la app, no en la ventana: en Windows el tema propio de la ventana le
            // gana al de la app, y `theme_set` dejaría de cambiarla. La ventana nace con el de la app.
            app.set_theme(modo.tema());
            app.manage(armar_las_actualizaciones(app.handle()));

            let con_bandeja = matches!(app.state::<Modo>().inner(), Modo::Propia(_));
            let mut ventana = WebviewWindowBuilder::new(app, "principal", WebviewUrl::App("tauri.html".into()))
                .title("Colmena")
                .inner_size(1280.0, 800.0)
                .min_inner_size(1024.0, 640.0)
                // Sin esto, Tauri (la página con wry, y la ventana con tao) se queda con el archivo que se arrastra y
                // la pantalla de entrega no lo recibe.
                .disable_drag_drop_handler()
                .drag_and_drop(false)
                .visible(!arranca_oculta(std::env::args(), con_bandeja));
            if mudanza == Mudanza::Hecha {
                ventana = ventana.initialization_script(RECORRIDO_VISTO);
            }
            let ventana = ventana.build()?;
            tema::pintar_el_fondo(&ventana)?;
            if con_bandeja {
                let avisar = app.handle().clone();
                escritorio::al_bloquear_o_suspender(&ventana, move || {
                    let _ = avisar.emit(VENTANA_LEJOS, ());
                })?;
            }
            apertura::terminar(&aviso);
            Ok(())
        })
        // En modo pruebas, cerrar la ventana la esconde: la app sigue junto al reloj y se sale desde la bandeja.
        // Desde ahí cuenta "mientras no estabas".
        .on_window_event(|ventana, evento| {
            let Modo::Propia(propia) = ventana.app_handle().state::<Modo>().inner() else { return };
            let app = ventana.app_handle().clone();
            match evento {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = ventana.hide();
                    let _ = app.emit(VENTANA_LEJOS, ());
                    let propia = propia.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        propia.anotar_el_cierre();
                        let _ = app.emit("panel:changed", ());
                    });
                }
                // Minimizarla también es dejar de mirarla; que la tape otra ventana, no.
                WindowEvent::Resized(_) if ventana.is_minimized().unwrap_or(false) => {
                    let _ = app.emit(VENTANA_LEJOS, ());
                }
                _ => {}
            }
        })
        // Leer el archivo puede tardar: se hace fuera del hilo de la ventana, para no trabarla.
        .register_asynchronous_uri_scheme_protocol(abrir::PROTOCOLO_DEL_VISOR, |ctx, pedido, respuesta| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || respuesta.respond(servir_al_visor(&app, &pedido)));
        })
        .invoke_handler(tauri::generate_handler![
            auth_get_state,
            auth_sign_in,
            auth_sign_out,
            auth_retry,
            brake_get_state,
            brake_stop,
            brake_resume,
            sync_get_state,
            sync_now,
            panel_get,
            materias_list,
            materias_get,
            materias_follow,
            miel_open,
            reminder_list,
            reminder_confirm,
            reminder_discard,
            reminder_accept_change,
            reminder_reject_change,
            reminder_mark_delivered,
            reminder_restore,
            reminder_edit,
            reminder_create,
            notifications_list,
            notifications_unread,
            notifications_mark_all_read,
            entregas_form,
            entregas_send,
            entregas_countdown,
            mensajes_teachers,
            mensajes_reply,
            mensajes_compose,
            entregas_get_simulation,
            entregas_set_simulation,
            material_get,
            material_search,
            material_progress,
            material_open,
            material_open_outside,
            material_show_in_folder,
            material_show_folder,
            material_download_now,
            material_pdf_texts_pending,
            material_pdf_text_save,
            calendar_get_state,
            calendar_connect,
            calendar_cancel,
            calendar_disconnect,
            calendar_dismiss,
            calendar_open_google,
            updates_get_state,
            updates_check,
            updates_install,
            tema::theme_set
        ])
        .build(contexto)
        .expect("no se pudo abrir Colmena (Rust)")
        .run({
            let mut salir = false;
            move |app, evento| match evento {
                tauri::RunEvent::ExitRequested { .. } => salir = true,
                // Al salir, una versión lista se instala sola, sin volver a abrir la app. Si Windows se apaga o un
                // instalador la cierra, llega `Exit` sin que nadie haya pedido salir: no es momento de instalar.
                tauri::RunEvent::Exit if salir => {
                    if let Some(actualizaciones) = app.try_state::<Actualizaciones>() {
                        actualizaciones.al_salir();
                    }
                }
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn con_la_colmena_de_antes_abierta_esta_se_detiene_sin_pisar_otro_motivo() {
        let (protegido, _) = archivo_protegido::de_prueba("freno-por-electron");
        let mut freno = Freno::abrir(Box::new(protegido), Box::new(chrono::Local::now), Box::new(|_| {}));
        let motivo = |freno: &mut Freno| match freno.estado() {
            EstadoDelFreno::Frenado { motivo, hasta, .. } => Some((motivo, hasta)),
            _ => None,
        };
        frenar_por_electron(&mut freno);
        assert!(motivo(&mut freno).is_some_and(|(m, hasta)| m.contains("Colmena de antes") && hasta.is_none()));

        // Reanudada con la otra abierta, se vuelve a detener.
        freno.reanudar();
        frenar_por_electron(&mut freno);
        assert!(motivo(&mut freno).is_some());

        freno.reanudar();
        freno.frenar("Lo detuviste.".into(), None);
        frenar_por_electron(&mut freno);
        assert_eq!(motivo(&mut freno).unwrap().0, "Lo detuviste.");
    }

    #[test]
    fn el_recorrido_queda_por_visto_con_la_clave_de_la_ventana() {
        assert!(include_str!("../../src/renderer/src/tour.ts").contains("'colmena:recorrido-visto'"));
        assert!(RECORRIDO_VISTO.contains("'colmena:recorrido-visto'"));
    }

    #[test]
    fn arranca_oculta_solo_con_el_argumento_y_la_bandeja() {
        let con = |argumentos: &[&str]| argumentos.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert!(arranca_oculta(con(&["colmena.exe", "--oculta"]), true));
        assert!(!arranca_oculta(con(&["colmena.exe"]), true));
        assert!(!arranca_oculta(con(&["--oculta"]), true));
        assert!(!arranca_oculta(con(&["colmena.exe", "--oculta"]), false));
    }

    #[test]
    fn valida_el_ingreso_que_llega_de_la_ventana_como_electron() {
        assert_eq!(validar_ingreso("alumno", "clave", "miel"), Ok(Sitio::Miel));
        assert_eq!(validar_ingreso("alumno", "clave", "ingreso"), Ok(Sitio::Ingreso));
        let invalidos = Err("Usuario o contraseña inválidos".to_string());
        assert_eq!(validar_ingreso("", "clave", "miel"), invalidos);
        assert_eq!(validar_ingreso("alumno", "", "miel"), invalidos);
        // 256 letras en UTF-16 entran; una más, no. Una ñ cuenta como una.
        assert_eq!(validar_ingreso(&"ñ".repeat(LARGO_MAXIMO), "clave", "miel"), Ok(Sitio::Miel));
        assert_eq!(validar_ingreso(&"a".repeat(LARGO_MAXIMO + 1), "clave", "miel"), invalidos);
        assert_eq!(validar_ingreso("alumno", &"😀".repeat(LARGO_MAXIMO / 2 + 1), "miel"), invalidos);
        assert_eq!(validar_ingreso("alumno", "clave", "Miel"), Err("MIeL inválido".to_string()));
    }
}
