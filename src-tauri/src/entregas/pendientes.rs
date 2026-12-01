//! Las entregas sin confirmar, que se siguen buscando después de cada vuelta, como `EntregasPendientes`
//! (`src/core/entregas/pendientes.ts`). Las prácticas no tienen contador: la vuelta siguiente lee la lista de esa
//! comisión aunque no toque la revisión completa, y si la entrega cambió, abre el detalle y guarda el historial
//! donde se busca.

use std::sync::{Arc, Mutex};

use chrono::TimeDelta;

use super::{mismo_archivo, EntregaSinConfirmar};
use crate::avisos::EntregaHecha;
use crate::base::{Base, ErrorDeBase};
use crate::ciclo::RelojLocal;
use crate::panel::iso;

/// Pasado esto sin aparecer en MIeL, se deja de buscar.
pub const DIAS_DE_BUSQUEDA: i64 = 3;

type Resultado<T> = Result<T, ErrorDeBase>;

pub struct EntregasPendientes {
    base: Arc<Mutex<Base>>,
    reloj: RelojLocal,
}

impl EntregasPendientes {
    pub fn new(base: Arc<Mutex<Base>>, reloj: RelojLocal) -> EntregasPendientes {
        EntregasPendientes { base, reloj }
    }

    #[allow(dead_code)] // Lo usan las entregas de la ventana, que llegan en el PR siguiente.
    pub fn anotar(&self, entrega: &EntregaSinConfirmar) -> Resultado<()> {
        self.base.lock().unwrap().escribir(|tx| {
            tx.execute(
                "INSERT OR REPLACE INTO entregas_sin_confirmar (comision_id, practica_id, archivo, entregas_antes, enviada_el)
                 VALUES (?, ?, ?, ?, ?)",
                rusqlite::params![entrega.comision_id, entrega.practica_id, entrega.archivo, entrega.entregas_antes as i64, entrega.enviada_el],
            )
        })?;
        Ok(())
    }

    /// Al confirmarla, o si al final no salió.
    #[allow(dead_code)] // Lo usan las entregas de la ventana, que llegan en el PR siguiente.
    pub fn olvidar(&self, entrega: &EntregaSinConfirmar) -> Resultado<()> {
        self.base.lock().unwrap().escribir(|tx| borrar(tx, &entrega.comision_id, &entrega.practica_id, &entrega.enviada_el))?;
        Ok(())
    }

    /// Comisiones cuya lista de prácticas no se leyó desde que salió una de sus entregas sin confirmar. Se lee una
    /// sola vez de más: después las sigue la revisión completa.
    pub fn comisiones(&self) -> Resultado<Vec<String>> {
        let base = self.base.lock().unwrap();
        let mut consulta = base.conexion().prepare(
            "SELECT DISTINCT e.comision_id FROM entregas_sin_confirmar e JOIN comisiones c ON c.id = e.comision_id
             WHERE c.practicas_leidas_el IS NULL OR c.practicas_leidas_el < e.enviada_el",
        )?;
        let comisiones = consulta.query_map([], |fila| fila.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(comisiones)
    }

    /// Después de cada vuelta: busca cada una en el historial guardado de su práctica. Las que aparecen dejan de
    /// buscarse y se devuelven, para avisar "Entrega registrada". Las que pasaron los días de búsqueda sin aparecer
    /// se descartan.
    pub fn comprobar(&self) -> Resultado<Vec<EntregaHecha>> {
        let limite = iso(((self.reloj)() - TimeDelta::days(DIAS_DE_BUSQUEDA)).fixed_offset());
        self.base.lock().unwrap().escribir(|tx| {
            let pendientes: Vec<(String, String, String, i64, String)> = tx
                .prepare(
                    "SELECT comision_id, practica_id, archivo, entregas_antes, enviada_el FROM entregas_sin_confirmar ORDER BY enviada_el",
                )?
                .query_map([], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut encontradas = vec![];
            for (comision_id, practica_id, archivo, antes, enviada_el) in pendientes {
                // El historial va de la más nueva a la más vieja.
                let entregas: Vec<(String, Option<i64>, Option<String>, String)> = tx
                    .prepare(
                        "SELECT fecha, numero, archivo, visto_el FROM practica_historial
                         WHERE comision_id = ? AND practica_id = ? AND tipo = 'entrega' ORDER BY fecha DESC",
                    )?
                    .query_map([&comision_id, &practica_id], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                // Es una de las de más, guardada después de enviar: así no cuenta una vieja del mismo archivo. En una
                // grupal, una de más puede ser de un compañero: tiene que ser el mismo archivo.
                let de_mas = entregas.len().saturating_sub(usize::try_from(antes).unwrap_or(0));
                let nueva = entregas[..de_mas]
                    .iter()
                    .find(|(_, _, en_miel, visto_el)| *visto_el >= enviada_el && en_miel.as_deref().is_none_or(|en_miel| mismo_archivo(en_miel, &archivo)));
                if let Some((fecha, numero, _, _)) = nueva {
                    let (comision_id, practica_id, fecha, numero) = (comision_id.clone(), practica_id.clone(), fecha.clone(), *numero);
                    encontradas.push(EntregaHecha { comision_id, practica_id, fecha, numero });
                }
                if nueva.is_some() || enviada_el < limite {
                    borrar(tx, &comision_id, &practica_id, &enviada_el)?;
                }
            }
            Ok(encontradas)
        })
    }
}

fn borrar(tx: &rusqlite::Transaction, comision_id: &str, practica_id: &str, enviada_el: &str) -> rusqlite::Result<usize> {
    tx.execute(
        "DELETE FROM entregas_sin_confirmar WHERE comision_id = ? AND practica_id = ? AND enviada_el = ?",
        [comision_id, practica_id, enviada_el],
    )
}

#[cfg(test)]
mod tests;
