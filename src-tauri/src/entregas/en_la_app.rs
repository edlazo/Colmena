//! Las entregas del modo pruebas: las páginas salen por la sesión del MIeL falso, y lo que rodea a una entrega es el
//! de la app (como `index.ts` de Electron arma `EntregasService`).

use std::sync::Arc;

use tauri::{AppHandle, Emitter};

use super::pendientes::EntregasPendientes;
use super::simulacion::Simulacion;
use super::{AlrededorDeLaEntrega, Entregas, EntregaSinConfirmar, PaginasDeEntrega};
use crate::avisos::{Avisador, EntregaHecha};
use crate::cliente::ErrorDeLectura;
use crate::guardado::Guardado;
use crate::paginas::{PaginaDeEntrega, PasoHistorial, Practica};
use crate::recordatorios::Recordatorios;
use crate::servicio_de_sesion::{EstadoDeSesion, ServicioDeSesion};
use crate::sesion::SesionMiel;
use crate::sesion_frenada::ErrorDePedido;
use crate::subida::Subida;

pub type EntregasDeLaApp = Entregas<PaginasDeLaApp, AlrededorEnLaApp>;

pub struct PaginasDeLaApp(pub Arc<ServicioDeSesion<SesionMiel>>);

impl PaginasDeEntrega for PaginasDeLaApp {
    async fn pagina_de_entrega(&self, comision_id: &str, practica_id: &str) -> Result<PaginaDeEntrega, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.pagina_de_entrega(comision_id, practica_id).await).await
    }

    async fn entregar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.0.con_el_cliente(async move |c| c.entregar(comision_id, subida).await).await
    }

    async fn practica(&self, comision_id: &str, practica_id: &str) -> Result<Vec<PasoHistorial>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.practica_a_mano(comision_id, practica_id).await).await
    }

    async fn practicas(&self, comision_id: &str) -> Result<Vec<Practica>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.practicas_a_mano(comision_id).await).await
    }

    async fn retomar_la_sesion(&self) -> bool {
        matches!(self.0.retomar().await, EstadoDeSesion::Adentro { .. })
    }
}

pub struct AlrededorEnLaApp {
    pub app: AppHandle,
    pub simulacion: Arc<Simulacion>,
    pub pendientes: Arc<EntregasPendientes>,
    pub guardado: Guardado,
    pub recordatorios: Arc<Recordatorios>,
    pub avisador: Arc<Avisador>,
}

impl AlrededorDeLaEntrega for AlrededorEnLaApp {
    fn simulacion(&self) -> bool {
        self.simulacion.prendida()
    }

    fn anotar(&self, entrega: &EntregaSinConfirmar) -> Result<(), String> {
        self.pendientes.anotar(entrega).map_err(|err| err.to_string())
    }

    fn olvidar(&self, entrega: &EntregaSinConfirmar) {
        if let Err(err) = self.pendientes.olvidar(entrega) {
            eprintln!("No se pudo borrar una entrega sin confirmar: {err}");
        }
    }

    fn guardar(&self, comision_id: &str, practica_id: &str, practicas: &[Practica], historial: &[PasoHistorial]) -> Result<(), String> {
        self.guardado.guardar_practicas(comision_id, practicas).map_err(|err| err.to_string())?;
        self.guardado.guardar_practica(comision_id, practica_id, historial).map_err(|err| err.to_string())?;
        Ok(())
    }

    /// Como al terminar una vuelta: el recordatorio pasa a entregado, las pantallas se actualizan y sale el aviso.
    fn registrada(&self, entrega: &EntregaHecha) {
        if let Err(err) = self.recordatorios.refrescar() {
            eprintln!("No se pudieron revisar los plazos: {err}");
        }
        for aviso in ["panel:changed", "materias:changed"] {
            let _ = self.app.emit(aviso, ());
        }
        if let Err(err) = self.avisador.entrega_registrada(entrega) {
            eprintln!("No se pudo avisar que se registró una entrega: {err}");
        }
    }
}
