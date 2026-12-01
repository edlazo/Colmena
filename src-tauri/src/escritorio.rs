//! Lo que Colmena muestra fuera de su ventana: el ícono junto al reloj, con "Detener todo" a mano aunque la
//! ventana esté cerrada (`src/main/tray.ts` y `tray-view.ts`), y los avisos de Windows (`notify` de
//! `src/main/index.ts`). Por ahora solo en el modo pruebas.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_winrt_notification::Toast;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDRETRY, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_RETRYCANCEL, MB_SETFOREGROUND, MB_YESNO, PBT_APMSUSPEND, WM_POWERBROADCAST,
    WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK,
};

use crate::avisos::{Mostrado, Tipo};
use crate::ciclo::EstadoDeLaSincronizacion;
use crate::freno::EstadoDelFreno;
use crate::horarios::es_de_dia;
use crate::mudanza::{Eleccion, ErrorDeMudanza};
use crate::pruebas::Pruebas;

/// Windows corta el texto del ícono a 127 caracteres.
const LARGO_DEL_TEXTO: usize = 127;

/// Cada cuánto se actualiza la bandeja sin cambios de estado: la hora de la próxima vuelta y la pausa por
/// horario igual cambian.
const CADA: Duration = Duration::from_secs(60);

/// Lo que muestra el ícono junto al reloj y su menú.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VistaDeLaBandeja {
    /// El nombre del ícono en `resources/`.
    pub icono: &'static str,
    /// Primera línea del menú y texto al pasar el mouse: el estado en palabras.
    pub estado: String,
    /// "Reanudar" cuando el freno espera a la persona; "Detener todo" en cualquier otro caso.
    pub reanudar: bool,
}

/// Como `trayView`, con la misma lectura del estado que la tarjeta de sincronización de la ventana.
pub fn vista_de_la_bandeja(sincronizacion: &EstadoDeLaSincronizacion, freno: &EstadoDelFreno, ahora: DateTime<Local>) -> VistaDeLaBandeja {
    let reanudar = matches!(freno, EstadoDelFreno::Frenado { hasta: None, .. });
    let vista = |icono, estado: String| VistaDeLaBandeja { icono, estado: recortar(&estado), reanudar };
    match (sincronizacion, freno) {
        (EstadoDeLaSincronizacion::Detenida, _) => vista("bandeja", "Colmena: sin sesión iniciada".into()),
        (_, EstadoDelFreno::Esperando { .. }) => vista("bandeja-pausa", "Colmena: en pausa por errores".into()),
        (_, EstadoDelFreno::Frenado { motivo, .. }) => vista("bandeja-frenada", format!("Detenida: {motivo}")),
        (EstadoDeLaSincronizacion::Corriendo { .. }, _) => vista("bandeja-sincronizando", "Colmena: sincronizando…".into()),
        (EstadoDeLaSincronizacion::SoloManual { ultimo_error: Some(_), .. }, _) => vista("bandeja-error", "Colmena: la última vuelta falló".into()),
        (EstadoDeLaSincronizacion::SoloManual { .. }, _) => vista("bandeja", "Colmena: próxima vuelta cuando toques Sincronizar ahora".into()),
        (EstadoDeLaSincronizacion::Esperando { proxima, ultimo_error, .. }, _) => {
            let proxima = DateTime::parse_from_rfc3339(proxima).map(|p| p.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
            if !es_de_dia(ahora) {
                vista("bandeja-pausa", format!("Colmena: en pausa por horario. Vuelve a las {proxima}"))
            } else if ultimo_error.is_some() {
                vista("bandeja-error", "Colmena: la última vuelta falló".into())
            } else {
                vista("bandeja", format!("Colmena: próxima vuelta {proxima}"))
            }
        }
    }
}

/// Lo corta para que entre, con puntos suspensivos, contando como `length` de JavaScript.
fn recortar(texto: &str) -> String {
    let unidades: Vec<u16> = texto.encode_utf16().collect();
    if unidades.len() <= LARGO_DEL_TEXTO {
        return texto.to_string();
    }
    format!("{}…", String::from_utf16_lossy(&unidades[..LARGO_DEL_TEXTO - 1]))
}

fn icono(nombre: &str) -> tauri::Result<Image<'static>> {
    let bytes: &'static [u8] = match nombre {
        "bandeja-sincronizando" => include_bytes!("../../resources/bandeja-sincronizando.png"),
        "bandeja-pausa" => include_bytes!("../../resources/bandeja-pausa.png"),
        "bandeja-frenada" => include_bytes!("../../resources/bandeja-frenada.png"),
        "bandeja-error" => include_bytes!("../../resources/bandeja-error.png"),
        _ => include_bytes!("../../resources/bandeja.png"),
    };
    Image::from_bytes(bytes)
}

/// Muestra la ventana, aunque esté escondida o minimizada.
pub fn mostrar_la_ventana(app: &AppHandle) {
    if let Some(ventana) = app.get_webview_window("principal") {
        let _ = ventana.unminimize();
        let _ = ventana.show();
        let _ = ventana.set_focus();
    }
}

/// Antes de que haya ventana: un cuadro de Windows con Reintentar y Cancelar o, si los datos no se pueden leer, con Sí
/// (empezar sin ellos) y No, que es lo que queda elegido.
pub fn preguntar_por_la_mudanza(err: &ErrorDeMudanza) -> Eleccion {
    let botones = if matches!(err, ErrorDeMudanza::Ilegible) { MB_YESNO | MB_DEFBUTTON2 } else { MB_RETRYCANCEL };
    let ancho = |texto: &str| texto.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (texto, titulo) = (ancho(&err.to_string()), ancho("Colmena"));
    // SAFETY: los dos textos terminan en cero y viven durante la llamada.
    match unsafe { MessageBoxW(std::ptr::null_mut(), texto.as_ptr(), titulo.as_ptr(), botones | MB_ICONWARNING | MB_SETFOREGROUND) } {
        IDRETRY => Eleccion::Reintentar,
        IDYES => Eleccion::Seguir,
        _ => Eleccion::Cerrar,
    }
}

/// El ícono junto al reloj. La primera línea del menú dice el estado, así no hace falta abrir la app para
/// saberlo.
pub fn armar_la_bandeja(app: &AppHandle, pruebas: Pruebas) -> tauri::Result<Arc<dyn Fn() + Send + Sync>> {
    let bandeja = TrayIconBuilder::with_id("colmena")
        .icon(icono("bandeja")?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|bandeja, evento| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = evento {
                mostrar_la_ventana(bandeja.app_handle());
            }
        })
        .build(app)?;
    let del_menu = pruebas.clone();
    app.on_menu_event(move |app, evento| match evento.id().as_ref() {
        "abrir" => mostrar_la_ventana(app),
        "detener" => del_menu.freno.lock().unwrap().frenar("Lo detuviste con \"Detener todo\".".into(), None),
        "reanudar" => del_menu.freno.lock().unwrap().reanudar(),
        "salir" => salir(app, del_menu.clone()),
        _ => {}
    });

    let app = app.clone();
    let actualizar: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let freno = pruebas.freno.lock().unwrap().estado();
        let vista = vista_de_la_bandeja(&pruebas.ciclo.estado(), &freno, Local::now());
        let _ = mostrar_la_vista(&app, &bandeja, &vista);
    });
    actualizar();
    let periodica = actualizar.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(CADA);
        periodica();
    });
    Ok(actualizar)
}

/// "Salir", como `before-quit` en Electron: antes de cerrar frena la sincronización esperando la vuelta en curso,
/// guarda los pedidos juntados y anota el cierre. Se sale igual si algo falla o tarda.
fn salir(app: &AppHandle, pruebas: Pruebas) {
    let a_la_vista = ventana_a_la_vista(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        pruebas.al_salir(a_la_vista).await;
        app.exit(0);
    });
}

pub fn ventana_a_la_vista(app: &AppHandle) -> bool {
    app.get_webview_window("principal").is_some_and(|v| v.is_visible().unwrap_or(false))
}

fn mostrar_la_vista(app: &AppHandle, bandeja: &TrayIcon, vista: &VistaDeLaBandeja) -> tauri::Result<()> {
    bandeja.set_icon(Some(icono(vista.icono)?))?;
    bandeja.set_tooltip(Some(&vista.estado))?;
    let freno = if vista.reanudar {
        MenuItem::with_id(app, "reanudar", "Reanudar", true, None::<&str>)?
    } else {
        MenuItem::with_id(app, "detener", "Detener todo", true, None::<&str>)?
    };
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "estado", &vista.estado, false, None::<&str>)?,
            &MenuItem::with_id(app, "abrir", "Abrir Colmena", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &freno,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?,
        ],
    )?;
    bandeja.set_menu(Some(menu))
}

type AlIrse = Box<dyn Fn() + Send + Sync>;

/// Avisa `al_irse` cuando se bloquea la PC o se suspende, como `powerMonitor` ('lock-screen' y 'suspend'): también
/// es dejar de mirar la ventana. Se llama desde el hilo de la ventana, al armarla.
pub fn al_bloquear_o_suspender(ventana: &WebviewWindow, al_irse: impl Fn() + Send + Sync + 'static) -> tauri::Result<()> {
    unsafe extern "system" fn mirar(hwnd: HWND, mensaje: u32, wparam: WPARAM, lparam: LPARAM, _: usize, datos: usize) -> LRESULT {
        let bloqueo = mensaje == WM_WTSSESSION_CHANGE && wparam == WTS_SESSION_LOCK as WPARAM;
        let suspension = mensaje == WM_POWERBROADCAST && wparam == PBT_APMSUSPEND as WPARAM;
        if bloqueo || suspension {
            // SAFETY: `datos` es el aviso que se dejó vivo para siempre al registrarlo.
            let al_irse = unsafe { &*(datos as *const AlIrse) };
            al_irse();
        }
        // SAFETY: es el procedimiento que sigue para esta misma ventana y este mismo mensaje.
        unsafe { DefSubclassProc(hwnd, mensaje, wparam, lparam) }
    }
    let hwnd = ventana.hwnd()?.0;
    // Queda mientras viva la ventana, que es lo que dura la app.
    let al_irse: AlIrse = Box::new(al_irse);
    let datos: &'static AlIrse = Box::leak(Box::new(al_irse));
    // SAFETY: la ventana existe y es de este hilo; `datos` no se libera nunca.
    unsafe {
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        SetWindowSubclass(hwnd, Some(mirar), 1, datos as *const AlIrse as usize);
    }
    Ok(())
}

/// Con la ventana de Colmena al frente, las novedades salen solo como aviso en la app, para no repetirlas.
/// Las entregas cercanas y el freno salen siempre también en Windows (`alsoInWindows`).
pub fn tambien_en_windows(tipo: Tipo, ventana_al_frente: bool) -> bool {
    !ventana_al_frente || matches!(tipo, Tipo::Entrega | Tipo::Freno)
}

/// Muestra un aviso: en la app si la ventana está al frente, y en Windows si corresponde. Tocar el de Windows
/// abre la ventana en la sección del aviso.
pub fn mostrar_el_aviso(app: &AppHandle, aviso: &Mostrado) {
    let al_frente = app
        .get_webview_window("principal")
        .is_some_and(|v| v.is_visible().unwrap_or(false) && v.is_focused().unwrap_or(false));
    if al_frente {
        let _ = app.emit("notifications:toast", aviso);
    }
    if !tambien_en_windows(aviso.tipo, al_frente) {
        return;
    }
    let seccion = if aviso.resumen {
        "notificaciones"
    } else if aviso.tipo == Tipo::Material {
        "material"
    } else {
        "panel"
    };
    aviso_de_windows(app, &aviso.titulo, &aviso.cuerpo, Some(seccion));
}

/// Un aviso de Windows. Tocarlo abre la ventana, en la sección que se le pase.
pub fn aviso_de_windows(app: &AppHandle, titulo: &str, cuerpo: &str, seccion: Option<&'static str>) {
    // Sin instalar, Windows no conoce a la app: los avisos salen a nombre de PowerShell.
    let app_id = if cfg!(debug_assertions) { Toast::POWERSHELL_APP_ID.to_string() } else { app.config().identifier.clone() };
    let app = app.clone();
    let _ = Toast::new(&app_id)
        .title(titulo)
        .text1(cuerpo)
        .on_activated(move |_| {
            mostrar_la_ventana(&app);
            if let Some(seccion) = seccion {
                let _ = app.emit("app:navigate", seccion);
            }
            Ok(())
        })
        .show();
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::panel::iso;

    fn a_las(dia: u32, hora: u32, minuto: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 10, dia, hora, minuto, 0).unwrap()
    }

    fn esperando(proxima: DateTime<Local>, ultimo_error: Option<&str>) -> EstadoDeLaSincronizacion {
        EstadoDeLaSincronizacion::Esperando {
            proxima: iso(proxima.fixed_offset()),
            ultima: Some(iso(a_las(14, 14, 52).fixed_offset())),
            ultimo_error: ultimo_error.map(str::to_string),
        }
    }

    fn frenado(motivo: &str) -> EstadoDelFreno {
        EstadoDelFreno::Frenado { motivo: motivo.into(), desde: iso(a_las(14, 15, 0).fixed_offset()), hasta: None }
    }

    /// Los casos de `tests/tray-view.test.ts`.
    #[test]
    fn la_bandeja_dice_el_estado_como_la_tarjeta_de_sincronizacion() {
        let en_marcha = EstadoDelFreno::EnMarcha;
        let vista = |icono, estado: &str, reanudar| VistaDeLaBandeja { icono, estado: estado.into(), reanudar };

        assert_eq!(vista_de_la_bandeja(&esperando(a_las(14, 15, 14), None), &en_marcha, a_las(14, 15, 2)), vista("bandeja", "Colmena: próxima vuelta 15:14", false));
        let corriendo = EstadoDeLaSincronizacion::Corriendo { manual: false, ultima: None };
        assert_eq!(vista_de_la_bandeja(&corriendo, &en_marcha, a_las(14, 15, 0)).icono, "bandeja-sincronizando");
        assert_eq!(
            vista_de_la_bandeja(&esperando(a_las(15, 7, 9), None), &en_marcha, a_las(14, 23, 10)),
            vista("bandeja-pausa", "Colmena: en pausa por horario. Vuelve a las 07:09", false)
        );
        assert_eq!(
            vista_de_la_bandeja(&esperando(a_las(14, 15, 14), None), &frenado("MIeL respondió 503."), a_las(14, 15, 5)),
            vista("bandeja-frenada", "Detenida: MIeL respondió 503.", true)
        );
        let errores = EstadoDelFreno::Esperando { motivo: "Errores.".into(), hasta: iso(a_las(14, 15, 40).fixed_offset()) };
        assert_eq!(
            vista_de_la_bandeja(&esperando(a_las(14, 15, 14), None), &errores, a_las(14, 15, 35)),
            vista("bandeja-pausa", "Colmena: en pausa por errores", false)
        );
        assert_eq!(vista_de_la_bandeja(&esperando(a_las(14, 15, 14), Some("MIeL no respondió")), &en_marcha, a_las(14, 15, 0)).icono, "bandeja-error");
        assert_eq!(
            vista_de_la_bandeja(&EstadoDeLaSincronizacion::Detenida, &en_marcha, a_las(14, 15, 0)),
            vista("bandeja", "Colmena: sin sesión iniciada", false)
        );
    }

    #[test]
    fn un_motivo_largo_se_corta_para_que_entre() {
        let vista = vista_de_la_bandeja(&esperando(a_las(14, 15, 14), None), &frenado(&"x".repeat(300)), a_las(14, 15, 0));
        assert_eq!(vista.estado.encode_utf16().count(), 127);
        assert!(vista.estado.ends_with('…'));
    }

    #[test]
    fn con_la_ventana_al_frente_solo_las_entregas_y_el_freno_salen_tambien_en_windows() {
        assert!(tambien_en_windows(Tipo::Docente, false));
        assert!(!tambien_en_windows(Tipo::Docente, true));
        assert!(tambien_en_windows(Tipo::Entrega, true));
        assert!(tambien_en_windows(Tipo::Freno, true));
    }
}
