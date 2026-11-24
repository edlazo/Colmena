//! El registro local de pedidos en la base propia, como `DatabaseRequestLog`
//! (`src/core/db/request-log.ts`): para revisar después qué hizo saltar el freno. Cada guardado reescribe
//! la base entera, así que durante una vuelta las anotaciones se juntan en memoria y se guardan todas al
//! terminarla. Fuera de una vuelta (inicio de sesión) se guardan enseguida.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Local, NaiveDate};
use rusqlite::params;

use crate::base::Base;
use crate::panel::iso;
use crate::sesion::Metodo;
use crate::sesion_frenada::{Anotacion, Registro};

/// Cuánto se conserva el registro.
const DIAS_QUE_SE_CONSERVA: i64 = 30;

pub struct RegistroEnLaBase {
    base: Arc<Mutex<Base>>,
    pendientes: Vec<Anotacion>,
    juntando: bool,
    /// Día de la última limpieza de lo viejo: se hace una vez por día.
    limpiado_el: Option<NaiveDate>,
}

impl RegistroEnLaBase {
    pub fn new(base: Arc<Mutex<Base>>) -> RegistroEnLaBase {
        RegistroEnLaBase { base, pendientes: vec![], juntando: false, limpiado_el: None }
    }

    /// Guarda en la base lo pendiente, en un solo guardado.
    fn guardar(&mut self) {
        let anotaciones = std::mem::take(&mut self.pendientes);
        let Some(ultima) = anotaciones.last() else { return };
        let hora = DateTime::parse_from_rfc3339(&ultima.hora).ok();
        let dia = hora.map(|hora| hora.with_timezone(&Local).date_naive());
        let limpiar = dia.is_some() && dia != self.limpiado_el;
        let guardado = self.base.lock().unwrap().escribir(|tx| {
            for anotacion in &anotaciones {
                let metodo = match anotacion.metodo {
                    Metodo::Get => "GET",
                    Metodo::Post => "POST",
                };
                tx.execute(
                    "INSERT INTO peticiones (hora, metodo, pagina, resultado, estado) VALUES (?, ?, ?, ?, ?)",
                    params![anotacion.hora, metodo, anotacion.pagina, anotacion.resultado.texto(), anotacion.estado],
                )?;
            }
            if let Some(hora) = hora.filter(|_| limpiar) {
                let mas_viejo = iso(hora - Duration::days(DIAS_QUE_SE_CONSERVA));
                tx.execute("DELETE FROM peticiones WHERE hora < ?", [mas_viejo])?;
            }
            Ok(())
        });
        // El registro es para revisar después: si no se puede guardar, el pedido sigue igual.
        if guardado.is_ok() && limpiar {
            self.limpiado_el = dia;
        }
    }
}

impl Registro for RegistroEnLaBase {
    fn anotar(&mut self, anotacion: Anotacion) {
        self.pendientes.push(anotacion);
        if !self.juntando {
            self.guardar();
        }
    }

    fn juntar(&mut self) {
        self.juntando = true;
    }

    fn guardar_lo_juntado(&mut self) {
        self.juntando = false;
        self.guardar();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::cifrado::clave_nueva;
    use crate::sesion_frenada::Final;

    fn base(nombre: &str) -> Arc<Mutex<Base>> {
        let carpeta = std::env::temp_dir().join(format!("colmena-registro-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&carpeta);
        let reloj = Arc::new(|| DateTime::parse_from_rfc3339("2026-10-13T12:00:00.000Z").unwrap());
        Arc::new(Mutex::new(Base::abrir(carpeta.join("datos.db"), clave_nueva(), reloj).unwrap()))
    }

    fn anotacion(hora: &str, pagina: &str, resultado: Final, estado: Option<u16>) -> Anotacion {
        Anotacion { hora: hora.into(), metodo: Metodo::Get, pagina: pagina.into(), resultado, estado }
    }

    fn filas(base: &Arc<Mutex<Base>>) -> Vec<(String, String, String, String, Option<i64>)> {
        let base = base.lock().unwrap();
        let mut consulta = base.conexion().prepare("SELECT hora, metodo, pagina, resultado, estado FROM peticiones ORDER BY id").unwrap();
        consulta
            .query_map([], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn guarda_cada_pedido_en_la_base() {
        let base = base("guarda");
        let mut registro = RegistroEnLaBase::new(base.clone());

        registro.anotar(anotacion("2026-10-14T13:00:00.000Z", "/principal/interno/", Final::Ok, Some(200)));
        registro.anotar(Anotacion { metodo: Metodo::Post, ..anotacion("2026-10-14T13:00:01.000Z", "/x", Final::Frenado, None) });

        assert_eq!(
            filas(&base),
            [
                ("2026-10-14T13:00:00.000Z".into(), "GET".into(), "/principal/interno/".into(), "ok".into(), Some(200)),
                ("2026-10-14T13:00:01.000Z".into(), "POST".into(), "/x".into(), "frenada".into(), None),
            ]
        );
    }

    #[test]
    fn borra_lo_de_hace_mas_de_30_dias() {
        let base = base("limpia");
        let mut registro = RegistroEnLaBase::new(base.clone());
        registro.anotar(anotacion("2026-09-01T13:00:00.000Z", "/vieja", Final::Ok, Some(200)));
        registro.anotar(anotacion("2026-09-20T13:00:00.000Z", "/reciente", Final::Ok, Some(200)));

        registro.anotar(anotacion("2026-10-14T13:00:00.000Z", "/hoy", Final::Error, Some(500)));

        let paginas: Vec<String> = filas(&base).into_iter().map(|f| f.2).collect();
        assert_eq!(paginas, ["/reciente", "/hoy"]);
    }

    #[test]
    fn durante_una_vuelta_junta_las_anotaciones_y_las_guarda_al_terminar() {
        let base = base("junta");
        let mut registro = RegistroEnLaBase::new(base.clone());

        registro.juntar();
        registro.anotar(anotacion("2026-10-14T13:00:00.000Z", "/principal/interno/", Final::Ok, Some(200)));
        registro.anotar(anotacion("2026-10-14T13:00:05.000Z", "/foro", Final::Ok, Some(200)));
        assert!(filas(&base).is_empty());

        registro.guardar_lo_juntado();
        assert_eq!(filas(&base).len(), 2);
        registro.anotar(anotacion("2026-10-14T13:30:00.000Z", "/principal/event/login/", Final::Ok, Some(200)));
        assert_eq!(filas(&base).len(), 3);
    }
}
