//! Los horarios de la sincronización automática, como `SyncSchedule` (`src/core/sync/schedule.ts`). Todo en
//! hora local de la PC.
//!
//! - De 23:00 a 07:00 no se sincroniza.
//! - La primera vuelta del día cae a una hora al azar entre las 07:00 y las 07:20.
//! - Después, una vuelta cada 12 a 28 minutos (20 minutos ± 40 %).
//! - Cerca de las 13:00, 17:00 y 21:00 hay una pausa; su inicio y su duración cambian cada día.
//! - La última vuelta del día cae a una hora al azar entre las 22:40 y las 23:00.

use std::collections::VecDeque;

use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};

use crate::vuelta::Azar;

const INICIO_DEL_DIA: f64 = 7.0 * 60.0;
const FIN_DEL_DIA: f64 = 23.0 * 60.0;
const VENTANA_DE_LA_PRIMERA: f64 = 20.0;
const VENTANA_DE_LA_ULTIMA: f64 = 20.0;
const INTERVALO: f64 = 20.0;
const VARIACION_DEL_INTERVALO: f64 = 0.4;
const INTERVALO_MINIMO: f64 = INTERVALO * (1.0 - VARIACION_DEL_INTERVALO);

/// Valores iniciales de las pausas; la especificación solo fija la hora aproximada.
const PAUSAS_CERCA_DE: [f64; 3] = [13.0 * 60.0, 17.0 * 60.0, 21.0 * 60.0];
const CORRIMIENTO_DE_LA_PAUSA: f64 = 20.0;
const MINUTOS_DE_PAUSA: (f64, f64) = (30.0, 60.0);

/// Al abrir la app se espera lo mismo que entre una página y la siguiente, en milisegundos.
const ESPERA_AL_ABRIR: (f64, f64) = (3_000.0, 15_000.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pausa {
    pub inicio: DateTime<Local>,
    pub fin: DateTime<Local>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDelDia {
    pub primera: DateTime<Local>,
    pub ultima: DateTime<Local>,
    pub pausas: Vec<Pausa>,
}

pub struct Horarios {
    azar: Azar,
    /// Los planes ya sorteados, del más viejo al más nuevo.
    planes: VecDeque<(NaiveDate, PlanDelDia)>,
}

impl Horarios {
    pub fn new(azar: Azar) -> Horarios {
        Horarios { azar, planes: VecDeque::new() }
    }

    /// Plan del día de `momento`. Se sortea una vez y no cambia mientras la app siga abierta.
    pub fn plan_de(&mut self, momento: DateTime<Local>) -> PlanDelDia {
        let dia = momento.date_naive();
        if let Some((_, plan)) = self.planes.iter().find(|(d, _)| *d == dia) {
            return plan.clone();
        }
        let primera = a_los_minutos(dia, INICIO_DEL_DIA + (self.azar)() * VENTANA_DE_LA_PRIMERA);
        let ultima = a_los_minutos(dia, FIN_DEL_DIA - VENTANA_DE_LA_ULTIMA + (self.azar)() * VENTANA_DE_LA_ULTIMA);
        let pausas = PAUSAS_CERCA_DE
            .iter()
            .map(|cerca| {
                let inicio = cerca + self.entre(-CORRIMIENTO_DE_LA_PAUSA, CORRIMIENTO_DE_LA_PAUSA);
                let fin = inicio + self.entre(MINUTOS_DE_PAUSA.0, MINUTOS_DE_PAUSA.1);
                Pausa { inicio: a_los_minutos(dia, inicio), fin: a_los_minutos(dia, fin) }
            })
            .collect();
        let plan = PlanDelDia { primera, ultima, pausas };
        self.planes.push_back((dia, plan.clone()));
        // Solo hacen falta el día en curso y el siguiente: se descarta el más viejo.
        if self.planes.len() > 3 {
            self.planes.pop_front();
        }
        plan
    }

    pub fn en_pausa(&mut self, momento: DateTime<Local>) -> bool {
        self.plan_de(momento).pausas.iter().any(|pausa| momento >= pausa.inicio && momento < pausa.fin)
    }

    /// Cuándo toca la próxima vuelta automática después de `momento`, que es cuando terminó la última vuelta
    /// o, si no corrió ninguna, el momento actual.
    pub fn proxima_despues(&mut self, momento: DateTime<Local>) -> DateTime<Local> {
        let plan = self.plan_de(momento);
        if f64::from(momento.hour() * 60 + momento.minute()) < INICIO_DEL_DIA {
            return plan.primera;
        }

        // Desde un rato antes de la última vuelta ya no entra otra: se sigue al día siguiente.
        let ultimo_llamado = plan.ultima - minutos(INTERVALO_MINIMO);
        if momento > ultimo_llamado {
            return self.plan_de(dia_siguiente(momento)).primera;
        }

        let intervalo = INTERVALO * (1.0 + VARIACION_DEL_INTERVALO * (2.0 * (self.azar)() - 1.0));
        let mut proxima = momento + Duration::milliseconds((intervalo * 60_000.0) as i64);
        if let Some(pausa) = plan.pausas.iter().find(|pausa| proxima >= pausa.inicio && proxima < pausa.fin) {
            proxima = pausa.fin;
        }
        if proxima > ultimo_llamado { plan.ultima } else { proxima }
    }

    /// Primera vuelta al abrir la app. De día sincroniza enseguida, salvo que la última vuelta haya sido hace
    /// muy poco; de noche espera a la primera vuelta de la mañana.
    pub fn al_abrir(&mut self, ahora: DateTime<Local>, ultima_vuelta: Option<DateTime<Local>>) -> DateTime<Local> {
        if !es_de_dia(ahora) {
            return self.proxima_despues(ahora);
        }
        if let Some(ultima) = ultima_vuelta {
            let desde_la_ultima = ahora - ultima;
            if desde_la_ultima >= Duration::zero() && desde_la_ultima < minutos(INTERVALO_MINIMO) {
                let proxima = self.proxima_despues(ultima);
                if proxima > ahora {
                    return proxima;
                }
            }
        }
        // Como `new Date(…)`: los milisegundos con fracción se truncan.
        ahora + Duration::milliseconds(self.entre(ESPERA_AL_ABRIR.0, ESPERA_AL_ABRIR.1) as i64)
    }

    fn entre(&mut self, minimo: f64, maximo: f64) -> f64 {
        minimo + (self.azar)() * (maximo - minimo)
    }
}

/// `minutos` con fracción, redondeados al milisegundo como `setMilliseconds(Math.round(…))`.
fn minutos(minutos: f64) -> Duration {
    Duration::milliseconds((minutos * 60_000.0).round() as i64)
}

/// La fecha de `dia` a tantos minutos (con fracción) de la medianoche.
fn a_los_minutos(dia: NaiveDate, minuto: f64) -> DateTime<Local> {
    medianoche(dia) + minutos(minuto)
}

/// ¿Es horario en el que la app puede sincronizar sola? También lo usa la bandeja para decir "en pausa por horario".
pub(crate) fn es_de_dia(momento: DateTime<Local>) -> bool {
    let minuto = f64::from(momento.hour() * 60 + momento.minute());
    (INICIO_DEL_DIA..FIN_DEL_DIA).contains(&minuto)
}

/// El primer momento de `dia` en hora local. Si la medianoche no existe (un cambio de hora a las 00:00, como
/// en Chile), el primero que sí existe, como `new Date(año, mes, día)`.
pub(crate) fn medianoche(dia: NaiveDate) -> DateTime<Local> {
    primer_momento(dia, |momento| Local.from_local_datetime(&momento).earliest())
}

/// Prueba la medianoche y, de media hora en media hora, las siguientes. Un cambio de hora nunca salta un día.
fn primer_momento<T>(dia: NaiveDate, en_la_zona: impl Fn(NaiveDateTime) -> Option<T>) -> T {
    let medianoche = dia.and_time(NaiveTime::MIN);
    (0..48).find_map(|media_hora| en_la_zona(medianoche + Duration::minutes(30 * media_hora))).expect("un día siempre tiene horas")
}

fn dia_siguiente(momento: DateTime<Local>) -> DateTime<Local> {
    medianoche(momento.date_naive().succ_opt().unwrap())
}

#[cfg(test)]
mod tests;
