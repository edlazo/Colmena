//! Escribir desde la app: las páginas salen por la sesión de MIeL, y lo que se sabe sin pedirle nada sale de la base.

use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, OptionalExtension};

use super::{AlrededorDeLaEscritura, Escritura, PaginasDeEscritura, SinConfirmar};
use crate::base::Base;
use crate::cliente::ErrorDeLectura;
use crate::paginas::{Docente, MensajeEnviado, MensajeEnviadoCompleto, Respuesta};
use crate::servicio_de_sesion::{EstadoDeSesion, ServicioDeSesion};
use crate::sesion::SesionMiel;
use crate::sesion_frenada::ErrorDePedido;
use crate::subida::Subida;

pub type EscrituraDeLaApp = Escritura<PaginasEnLaApp, BaseDeLaApp>;

pub struct PaginasEnLaApp(pub Arc<ServicioDeSesion<SesionMiel>>);

impl PaginasDeEscritura for PaginasEnLaApp {
    async fn docentes(&self, comision_id: &str) -> Result<Vec<Docente>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.docentes_para_redactar(comision_id).await).await
    }

    async fn formulario_de_respuesta(&self, comision_id: &str, mensaje_id: &str) -> Result<Option<Respuesta>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.formulario_de_respuesta(comision_id, mensaje_id).await).await
    }

    async fn responder(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.0.con_el_cliente(async move |c| c.responder(comision_id, subida).await).await
    }

    async fn redactar(&self, comision_id: &str, subida: Subida) -> Result<(), ErrorDePedido> {
        self.0.con_el_cliente(async move |c| c.redactar(comision_id, subida).await).await
    }

    async fn enviados(&self, comision_id: &str) -> Result<Vec<MensajeEnviado>, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.enviados(comision_id).await).await
    }

    async fn enviado(&self, comision_id: &str, id: &str) -> Result<MensajeEnviadoCompleto, ErrorDeLectura> {
        self.0.con_el_cliente(async |c| c.enviado(comision_id, id).await).await
    }

    async fn retomar_la_sesion(&self) -> bool {
        matches!(self.0.retomar().await, EstadoDeSesion::Adentro { .. })
    }
}

pub struct BaseDeLaApp(pub Arc<Mutex<Base>>);

impl AlrededorDeLaEscritura for BaseDeLaApp {
    fn seguida(&self, comision_id: &str) -> Result<bool, String> {
        seguida(self.0.lock().unwrap().conexion(), comision_id).map_err(|err| err.to_string())
    }

    fn mensaje_guardado(&self, comision_id: &str, mensaje_id: &str) -> Result<bool, String> {
        mensaje_guardado(self.0.lock().unwrap().conexion(), comision_id, mensaje_id).map_err(|err| err.to_string())
    }

    fn sin_confirmar(&self, comision_id: &str) -> Result<Option<SinConfirmar>, String> {
        let guardado = self.0.lock().unwrap().ajuste(&clave_sin_confirmar(comision_id)).map_err(|err| err.to_string())?;
        // Uno que no se entiende no sirve para buscar: se sigue como si no estuviera.
        Ok(guardado.and_then(|json| serde_json::from_str(&json).ok()))
    }

    fn anotar_sin_confirmar(&self, comision_id: &str, pendiente: Option<&SinConfirmar>) -> Result<(), String> {
        let json = pendiente.map(|p| serde_json::to_string(p).map_err(|err| err.to_string())).transpose()?;
        let clave = clave_sin_confirmar(comision_id);
        self.0.lock().unwrap().escribir(|tx| anotar(tx, &clave, json.as_deref())).map(|_| ()).map_err(|err| err.to_string())
    }
}

/// En los ajustes de la base, que se borran con los datos de la cuenta.
fn clave_sin_confirmar(comision_id: &str) -> String {
    format!("mensaje_sin_confirmar:{comision_id}")
}

fn anotar(base: &Connection, clave: &str, json: Option<&str>) -> rusqlite::Result<usize> {
    match json {
        Some(json) => base.execute("INSERT OR REPLACE INTO ajustes (clave, valor) VALUES (?1, ?2)", [clave, json]),
        None => base.execute("DELETE FROM ajustes WHERE clave = ?1", [clave]),
    }
}

fn seguida(base: &Connection, comision_id: &str) -> rusqlite::Result<bool> {
    let seguida = base.query_row("SELECT seguida FROM comisiones WHERE id = ?1", [comision_id], |f| f.get(0)).optional()?;
    Ok(seguida == Some(true))
}

fn mensaje_guardado(base: &Connection, comision_id: &str, mensaje_id: &str) -> rusqlite::Result<bool> {
    let encontrado = base
        .query_row("SELECT 1 FROM mensajes WHERE id = ?1 AND comision_id = ?2", params![mensaje_id, comision_id], |_| Ok(()))
        .optional()?;
    Ok(encontrado.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Connection {
        let base = Connection::open_in_memory().unwrap();
        base.execute_batch(include_str!("../../../fixtures/espejo/esquema.sql")).unwrap();
        base.execute_batch(
            "INSERT INTO comisiones (id, nombre, codigo, comision, rol, orden, seguida)
             VALUES ('1001', 'Álgebra', '2001', '01-1300', 'Alumno/a', 0, 1),
                    ('1002', 'Física', '2002', '01-1300', 'Alumno/a', 1, 0);
             INSERT INTO mensajes (id, comision_id, fecha, remitente, asunto, leido, adjunto, de_practica, previo, visto_el)
             VALUES ('70002', '1001', '2026-10-02', 'Docente, Ana', 'Entrega del TP 1', 1, 0, 0, 0, 'x');",
        )
        .unwrap();
        base
    }

    #[test]
    fn solo_se_sigue_una_comision_marcada_como_seguida() {
        let base = base();
        assert_eq!((seguida(&base, "1001"), seguida(&base, "1002"), seguida(&base, "1003")), (Ok(true), Ok(false), Ok(false)));
    }

    #[test]
    fn lo_sin_confirmar_se_anota_por_comision_en_los_ajustes_y_se_olvida() {
        let base = base();
        let leer = |comision: &str| base.query_row("SELECT valor FROM ajustes WHERE clave = ?1", [clave_sin_confirmar(comision)], |f| f.get::<_, String>(0)).optional().unwrap();

        anotar(&base, &clave_sin_confirmar("1001"), Some("{}")).unwrap();
        anotar(&base, &clave_sin_confirmar("1001"), Some("{\"otro\":1}")).unwrap();
        assert_eq!((leer("1001").as_deref(), leer("1002")), (Some("{\"otro\":1}"), None));

        anotar(&base, &clave_sin_confirmar("1001"), None).unwrap();
        assert_eq!(leer("1001"), None);
    }

    #[test]
    fn el_mensaje_tiene_que_estar_guardado_en_esa_comision() {
        let base = base();
        assert_eq!(mensaje_guardado(&base, "1001", "70002"), Ok(true));
        assert_eq!(mensaje_guardado(&base, "1002", "70002"), Ok(false));
        assert_eq!(mensaje_guardado(&base, "1001", "70003"), Ok(false));
    }
}
