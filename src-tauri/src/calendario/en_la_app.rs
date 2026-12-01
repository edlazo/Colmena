//! Google Calendar en el modo pruebas, como en `index.ts` de Electron: el permiso y los pedidos salen al Google falso,
//! el id del calendario va junto al permiso en `google.bin`, y conectar abre el navegador de Windows.

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::api::CalendarioDeGoogle;
use super::google::{CuentaDeGoogle, ErrorDeGoogle, PermisoDeGoogle, Sobrante};
use super::http::HttpDeVerdad;
use super::ingreso;
use super::servicio::{CalendarioDeLaCuenta, CargaDeEntregas, CuentaDeGoogleConectable};
use super::sincronizar::{CargaDelCalendario, IdDelCalendario};

pub type PermisoDeLaApp = PermisoDeGoogle<HttpDeVerdad>;
pub type CargaDeLaApp = CargaDelCalendario<CalendarioDeGoogle<HttpDeVerdad>>;
pub type CalendarioDeLaApp = CalendarioDeLaCuenta<GoogleDeLaApp, CargaDeLaApp>;

/// La cuenta de Google de la app: su permiso y el navegador para conectarla.
pub struct GoogleDeLaApp {
    pub permiso: Arc<PermisoDeLaApp>,
    /// Abre una dirección en el navegador de Windows.
    pub abrir: Box<dyn Fn(&str) + Send + Sync>,
}

impl CuentaDeGoogleConectable for GoogleDeLaApp {
    fn cuenta(&self) -> Option<CuentaDeGoogle> {
        self.permiso.cuenta()
    }

    fn anotar_la_carga(&self, synced_at: &str) -> Result<(), ErrorDeGoogle> {
        self.permiso.actualizar(|cuenta| cuenta.synced_at = Some(synced_at.into()))
    }

    async fn desconectar(&self, sobrante: Option<Sobrante>, calendar_id: Option<String>) -> Result<(), ErrorDeGoogle> {
        self.permiso.desconectar(sobrante, calendar_id).await
    }

    async fn ingresar(&self, cancelar: CancellationToken) -> Result<(), String> {
        ingreso::conectar(&self.permiso, |url| (self.abrir)(url), &cancelar, ingreso::ESPERA).await
    }
}

/// El id del calendario "Colmena", junto al permiso.
pub struct IdEnLaCuenta(pub Arc<PermisoDeLaApp>);

impl IdDelCalendario for IdEnLaCuenta {
    fn leer(&self) -> Option<String> {
        self.0.cuenta()?.calendar_id
    }

    fn guardar(&self, id: Option<String>) -> Result<(), ErrorDeGoogle> {
        self.0.actualizar(|cuenta| cuenta.calendar_id = id)
    }
}

impl CargaDeEntregas for CargaDeLaApp {
    async fn correr(&self) -> Result<(), ErrorDeGoogle> {
        CargaDelCalendario::correr(self).await
    }

    fn cantidad(&self) -> i64 {
        CargaDelCalendario::cantidad(self)
    }

    fn olvidar(&self) -> Result<(), ErrorDeGoogle> {
        CargaDelCalendario::olvidar(self)
    }

    async fn borrar(&self) -> Result<(), ErrorDeGoogle> {
        CargaDelCalendario::borrar(self).await
    }
}
