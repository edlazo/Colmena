//! El material en el modo pruebas, como en `index.ts` de Electron: los archivos salen por la sesión del MIeL falso,
//! el material bajado es de la cuenta y se abre con los programas de Windows.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, OnceLock};

use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::abrir::{AbridorDelMaterial, AlrededorDeLaApertura, Escritorio};
use super::bajada::BajadaDelMaterial;
use super::bajador::PaginasDelMaterial;
use crate::base::ErrorDeBase;
use crate::cliente::ErrorDeLectura;
use crate::cuenta::{DatosDeLaCuenta, DatosEnLaBase};
use crate::freno::Clase;
use crate::servicio_de_sesion::{EstadoDeSesion, ServicioDeSesion};
use crate::sesion::SesionMiel;

pub type BajadaDeLaApp = BajadaDelMaterial<PaginasDelMaterialDeLaApp>;
pub type AbridorDeLaApp = AbridorDelMaterial<EscritorioDeWindows, AlrededorDeLaAperturaEnLaApp>;

pub struct PaginasDelMaterialDeLaApp(pub Arc<ServicioDeSesion<SesionMiel>>);

impl PaginasDelMaterial for PaginasDelMaterialDeLaApp {
    async fn bajar(&self, ruta: &str, clase: Clase, cancelar: &CancellationToken) -> Result<Vec<u8>, ErrorDeLectura> {
        self.0.bajar(ruta, clase, cancelar).await
    }

    async fn retomar_la_sesion(&self) -> bool {
        matches!(self.0.retomar().await, EstadoDeSesion::Adentro { .. })
    }
}

/// Los datos de la cuenta con su material: antes de borrar la cuenta (al cerrar sesión, o al entrar con otro
/// usuario), se corta la bajada y se borra el material de la PC, como `beforeWipe`.
pub struct DatosConMaterial {
    pub datos: DatosEnLaBase,
    /// La bajada se arma después del servicio de sesión, que la usa para bajar.
    pub material: Arc<OnceLock<Arc<BajadaDeLaApp>>>,
}

impl DatosConMaterial {
    fn borrar_el_material(&self) {
        if let Some(material) = self.material.get() {
            // No se puede esperar a que termine el archivo en camino: se corta y lo que llegue ya no se guarda.
            material.cortar();
            material.borrar_lo_bajado();
        }
    }
}

impl DatosDeLaCuenta for DatosConMaterial {
    fn reclamar(&self, usuario: &str) -> Result<(), ErrorDeBase> {
        if self.datos.es_de_otra_cuenta(usuario)? {
            self.borrar_el_material();
        }
        self.datos.reclamar(usuario)
    }

    fn borrar(&self) -> Result<(), ErrorDeBase> {
        self.borrar_el_material();
        self.datos.borrar()
    }

    fn nombre(&self) -> Option<String> {
        self.datos.nombre()
    }
}

/// Lo que hace Windows por la app, como `shell` de Electron.
pub struct EscritorioDeWindows;

impl Escritorio for EscritorioDeWindows {
    fn abrir(&self, ruta: &Path) -> Result<(), String> {
        abrir_con_windows(ruta.as_os_str()).map_err(|()| "Windows no pudo abrir el archivo.".to_string())
    }

    fn abrir_en_el_navegador(&self, url: &str) -> Result<(), String> {
        abrir_con_windows(OsStr::new(url)).map_err(|()| "Windows no pudo abrir la dirección en el navegador.".to_string())
    }

    fn mostrar_en_la_carpeta(&self, ruta: &Path) {
        // El Explorador abre la carpeta con el archivo elegido. La ruta va entre comillas: tiene espacios.
        let mut explorador = Command::new("explorer.exe");
        explorador.raw_arg(format!("/select,\"{}\"", ruta.display()));
        if let Err(err) = explorador.spawn() {
            eprintln!("No se pudo mostrar el archivo en su carpeta: {err}");
        }
    }
}

/// Abre un archivo, una carpeta o una dirección con su programa de Windows.
///
/// Windows pide COM iniciado en modo apartamento antes de `ShellExecuteExW`, porque algunos programas
/// asociados lo usan. Los hilos de tokio no lo tienen, así que la llamada va en un hilo propio. Como ese
/// hilo termina enseguida, `SEE_MASK_NOASYNC` hace que Windows termine de abrir antes de volver.
fn abrir_con_windows(que: &OsStr) -> Result<(), ()> {
    let ancho = |texto: &OsStr| texto.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (verbo, que) = (ancho(OsStr::new("open")), ancho(que));
    let hilo = std::thread::spawn(move || {
        // SAFETY: COM se inicia y se cierra en este mismo hilo; las dos cadenas terminan en 0 y viven
        // hasta que vuelve la llamada; lo demás puede ir vacío.
        unsafe {
            let com = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
            let mut pedido = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOASYNC,
                lpVerb: verbo.as_ptr(),
                lpFile: que.as_ptr(),
                nShow: SW_SHOWNORMAL,
                ..Default::default()
            };
            let abrio = ShellExecuteExW(&mut pedido) != 0;
            if com >= 0 {
                CoUninitialize();
            }
            abrio
        }
    });
    if hilo.join().unwrap_or(false) { Ok(()) } else { Err(()) }
}

/// Alrededor de abrir: bajar el archivo con la bajada de la app y avisarle a MIeL por su sesión.
pub struct AlrededorDeLaAperturaEnLaApp {
    pub app: AppHandle,
    pub bajada: Arc<BajadaDeLaApp>,
    pub servicio: Arc<ServicioDeSesion<SesionMiel>>,
}

impl AlrededorDeLaApertura for AlrededorDeLaAperturaEnLaApp {
    async fn bajar_ahora(&self, comision_id: &str, id: &str) -> Result<(), String> {
        self.bajada.bajar_ahora(comision_id, id).await.map_err(|corte| corte.to_string())
    }

    fn avisar_que_se_abrio(&self, comision_id: &str, id: &str) {
        let (servicio, comision_id, id) = (self.servicio.clone(), comision_id.to_string(), id.to_string());
        tauri::async_runtime::spawn(async move {
            if let Err(err) = servicio.con_el_cliente(async |c| c.marcar_abierto(&comision_id, &id).await).await {
                eprintln!("No se pudo avisar a MIeL que se abrió el material: {}", err.mensaje());
            }
        });
    }

    fn al_cambiar(&self) {
        let _ = self.app.emit("material:changed", ());
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use super::*;
    use crate::archivo_protegido::ArchivoProtegido;
    use crate::base::Base;
    use crate::cifrado::clave_nueva;
    use crate::cliente::ClienteMiel;
    use crate::credenciales::ArchivoDeCredenciales;
    use crate::freno::Freno;
    use crate::material::bajada::AlrededorDeLaBajada;
    use crate::material::bajador::Bajador;
    use crate::material::Archivos;
    use crate::sesion_frenada::SesionFrenada;

    /// Los datos de "alumno", con un archivo bajado y su texto, en una carpeta nueva.
    fn datos(nombre: &str) -> (DatosConMaterial, PathBuf) {
        let carpeta = std::env::temp_dir().join(format!("colmena-datos-con-material-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        let base = Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), Arc::new(|| chrono::Local::now().fixed_offset())).unwrap()));
        let protegido = |nombre: &str| ArchivoProtegido::new(carpeta.join(nombre));
        let freno = Freno::abrir(Box::new(protegido("freno.bin")), Box::new(chrono::Local::now), Box::new(|_| {}));
        let sesion = SesionMiel::new("http://127.0.0.1:9", "es-419", protegido("sesion.bin")).unwrap();
        let servicio = ServicioDeSesion::new(
            ClienteMiel::new(SesionFrenada::new(sesion, Arc::new(Mutex::new(freno)))),
            ArchivoDeCredenciales(protegido("credenciales.bin")),
            Box::new(DatosEnLaBase(base.clone())),
            Box::new(|_| "http://127.0.0.1:9".into()),
        );
        let (archivos, textos) = (Archivos::new(carpeta.join("material")), Archivos::new(carpeta.join("material-texto")));
        let paginas = PaginasDelMaterialDeLaApp(Arc::new(servicio));
        let bajador = Bajador::new(base.clone(), paginas, archivos, textos, Arc::new(chrono::Local::now));
        let alrededor = AlrededorDeLaBajada {
            vuelta_corriendo: Box::new(|| false),
            pedidos_de_hoy: Box::new(|| 0),
            lugar_en_la_vuelta: Box::new(|| 0),
            al_cambiar: Box::new(|| {}),
            al_cargar: Box::new(|_| {}),
            esperar: Box::new(|_| Box::pin(async {})),
            azar: Mutex::new(Box::new(|| 0.0)),
        };
        let material: Arc<OnceLock<Arc<BajadaDeLaApp>>> = Arc::default();
        let _ = material.set(Arc::new(BajadaDelMaterial::new(bajador, alrededor)));
        let datos = DatosConMaterial { datos: DatosEnLaBase(base), material };
        datos.datos.reclamar("alumno").unwrap();
        for sub in ["material", "material-texto"] {
            fs::create_dir_all(carpeta.join(sub).join("1001")).unwrap();
            fs::write(carpeta.join(sub).join("1001/7-apunte.pdf"), "x").unwrap();
        }
        (datos, carpeta)
    }

    fn hay_material(carpeta: &Path) -> (bool, bool) {
        (carpeta.join("material/1001/7-apunte.pdf").exists(), carpeta.join("material-texto/1001/7-apunte.pdf").exists())
    }

    #[test]
    fn entrar_con_otra_cuenta_borra_el_material_de_la_anterior_y_con_la_misma_no() {
        let (datos, carpeta) = datos("reclamar");
        datos.reclamar("ALUMNO").unwrap();
        assert_eq!(hay_material(&carpeta), (true, true));

        datos.reclamar("otra").unwrap();
        assert_eq!(hay_material(&carpeta), (false, false));
    }

    #[test]
    fn cerrar_sesion_borra_el_material() {
        let (datos, carpeta) = datos("borrar");
        datos.borrar().unwrap();
        assert_eq!(hay_material(&carpeta), (false, false));
    }
}
