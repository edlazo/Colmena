//! La bajada del material en el modo pruebas: los archivos salen por la sesión del MIeL falso, y el material bajado
//! es de la cuenta, como en `index.ts` de Electron.

use std::sync::{Arc, OnceLock};

use tokio_util::sync::CancellationToken;

use super::bajada::BajadaDelMaterial;
use super::bajador::PaginasDelMaterial;
use crate::base::ErrorDeBase;
use crate::cliente::ErrorDeLectura;
use crate::cuenta::{DatosDeLaCuenta, DatosEnLaBase};
use crate::freno::Clase;
use crate::servicio_de_sesion::{EstadoDeSesion, ServicioDeSesion};
use crate::sesion::SesionMiel;

pub type BajadaDeLaApp = BajadaDelMaterial<PaginasDelMaterialDeLaApp>;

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
