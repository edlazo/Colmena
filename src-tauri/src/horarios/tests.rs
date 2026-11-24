//! Los casos de `tests/schedule.test.ts`.

use std::collections::BTreeMap;

use chrono::Datelike;

use super::*;

#[test]
fn si_la_medianoche_no_existe_el_dia_empieza_en_la_primera_hora_que_si() {
    let dia = NaiveDate::from_ymd_opt(2026, 9, 6).unwrap();
    // Como en Chile el día del cambio de hora: de 23:59:59 se pasa a la 01:00.
    let empieza = primer_momento(dia, |momento| (momento.hour() >= 1).then_some(momento));
    assert_eq!(empieza, dia.and_hms_opt(1, 0, 0).unwrap());
    assert_eq!(primer_momento(dia, Some), dia.and_hms_opt(0, 0, 0).unwrap());
}

/// Hora local del día indicado de octubre de 2026.
fn a_las(dia: u32, hora: u32, minuto: u32, segundo: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 10, dia, hora, minuto, segundo).unwrap()
}

fn hoy(hora: u32, minuto: u32) -> DateTime<Local> {
    a_las(14, hora, minuto, 0)
}

fn minuto_del_dia(momento: DateTime<Local>) -> f64 {
    f64::from(momento.hour() * 60 + momento.minute()) + f64::from(momento.second()) / 60.0
}

fn con_azar(valor: f64) -> Horarios {
    Horarios::new(Box::new(move || valor))
}

/// Con el azar clavado en la mitad: primera vuelta 07:10, última 22:50, intervalo de 20 minutos, pausas
/// 13:00-13:45, 17:00-17:45 y 21:00-21:45, y 9 segundos de espera al abrir.
fn parejo() -> Horarios {
    con_azar(0.5)
}

/// El mismo generador con semilla del test de Electron (mulberry32), para repetir la misma secuencia.
fn con_semilla(semilla: i32) -> Horarios {
    let mut estado = semilla;
    Horarios::new(Box::new(move || {
        estado = estado.wrapping_add(0x6d2b79f5);
        let mut t = (estado ^ ((estado as u32) >> 15) as i32).wrapping_mul(1 | estado);
        t = (t.wrapping_add((t ^ ((t as u32) >> 7) as i32).wrapping_mul(61 | t))) ^ t;
        f64::from((t ^ ((t as u32) >> 14) as i32) as u32) / 4_294_967_296.0
    }))
}

#[test]
fn sortea_la_primera_vuelta_entre_las_7_y_las_7_20_y_la_ultima_entre_las_22_40_y_las_23() {
    assert_eq!(con_azar(0.0).plan_de(hoy(10, 0)).primera, hoy(7, 0));
    assert_eq!(con_azar(0.0).plan_de(hoy(10, 0)).ultima, hoy(22, 40));
    assert_eq!(parejo().plan_de(hoy(10, 0)).primera, hoy(7, 10));
    assert_eq!(parejo().plan_de(hoy(10, 0)).ultima, hoy(22, 50));
}

#[test]
fn pone_una_pausa_cerca_de_las_13_las_17_y_las_21() {
    let pausa = |hora| Pausa { inicio: hoy(hora, 0), fin: hoy(hora, 45) };
    assert_eq!(parejo().plan_de(hoy(10, 0)).pausas, [pausa(13), pausa(17), pausa(21)]);
}

#[test]
fn el_plan_no_cambia_durante_el_dia_pero_si_de_un_dia_al_otro() {
    let mut horarios = con_semilla(7);
    assert_eq!(horarios.plan_de(hoy(9, 0)), horarios.plan_de(hoy(18, 0)));
    assert_ne!(horarios.plan_de(hoy(9, 0)).primera.minute(), horarios.plan_de(a_las(15, 9, 0, 0)).primera.minute());
}

#[test]
fn de_dia_la_proxima_vuelta_llega_entre_12_y_28_minutos_despues() {
    assert_eq!(con_azar(0.0).proxima_despues(hoy(10, 0)), hoy(10, 12));
    assert_eq!(parejo().proxima_despues(hoy(10, 0)), hoy(10, 20));
    assert!(con_azar(0.999999).proxima_despues(hoy(10, 0)) < hoy(10, 28));
}

#[test]
fn de_madrugada_espera_a_la_primera_vuelta_de_la_manana() {
    assert_eq!(parejo().proxima_despues(hoy(2, 30)), hoy(7, 10));
}

#[test]
fn si_la_proxima_cae_en_una_pausa_pasa_al_final_de_la_pausa() {
    assert_eq!(parejo().proxima_despues(hoy(12, 45)), hoy(13, 45));
    assert_eq!(parejo().proxima_despues(hoy(13, 10)), hoy(13, 45));
}

#[test]
fn cerca_del_cierre_la_proxima_es_la_ultima_vuelta_del_dia() {
    assert_eq!(parejo().proxima_despues(hoy(22, 25)), hoy(22, 50));
}

#[test]
fn despues_de_la_ultima_vuelta_sigue_al_otro_dia() {
    assert_eq!(parejo().proxima_despues(hoy(22, 50)), a_las(15, 7, 10, 0));
    assert_eq!(parejo().proxima_despues(hoy(23, 30)), a_las(15, 7, 10, 0));
}

#[test]
fn al_abrir_de_dia_sincroniza_a_los_pocos_segundos() {
    assert_eq!(parejo().al_abrir(hoy(10, 0), None), a_las(14, 10, 0, 9));
    assert_eq!(parejo().al_abrir(hoy(10, 0), Some(hoy(8, 0))), a_las(14, 10, 0, 9));
}

#[test]
fn al_abrir_si_la_ultima_vuelta_fue_hace_muy_poco_respeta_el_intervalo() {
    assert_eq!(parejo().al_abrir(hoy(10, 0), Some(hoy(9, 55))), hoy(10, 15));
}

#[test]
fn al_abrir_de_noche_espera_a_la_manana() {
    assert_eq!(parejo().al_abrir(hoy(1, 0), Some(hoy(0, 55))), hoy(7, 10));
    assert_eq!(parejo().al_abrir(hoy(23, 5), None), a_las(15, 7, 10, 0));
}

/// Un mes de vueltas con horarios al azar: de cada día, el plan vigente en ese momento y sus vueltas.
fn un_mes() -> (Horarios, BTreeMap<u32, (PlanDelDia, Vec<DateTime<Local>>)>) {
    let mut horarios = con_semilla(2026);
    let mut dias: BTreeMap<u32, (PlanDelDia, Vec<DateTime<Local>>)> = BTreeMap::new();
    let mut momento = a_las(1, 0, 0, 0);
    loop {
        momento = horarios.proxima_despues(momento);
        if momento.day() > 30 {
            break;
        }
        let plan = horarios.plan_de(momento);
        dias.entry(momento.day()).or_insert_with(|| (plan, vec![])).1.push(momento);
    }
    (horarios, dias)
}

#[test]
fn en_un_mes_ninguna_vuelta_cae_de_noche_ni_dentro_de_una_pausa() {
    let (horarios, dias) = un_mes();
    assert_eq!(dias.len(), 30);
    for (plan, vueltas) in dias.values() {
        for vuelta in vueltas {
            assert!(horarios.es_de_dia(*vuelta));
            assert!(!plan.pausas.iter().any(|p| *vuelta >= p.inicio && *vuelta < p.fin));
        }
    }
}

#[test]
fn en_un_mes_cada_dia_empieza_entre_las_7_y_las_7_20_y_termina_entre_las_22_40_y_las_23() {
    let (_, dias) = un_mes();
    for (_, vueltas) in dias.values() {
        let (primera, ultima) = (minuto_del_dia(vueltas[0]), minuto_del_dia(*vueltas.last().unwrap()));
        assert!((7.0 * 60.0..7.0 * 60.0 + 20.0).contains(&primera), "{primera}");
        assert!((22.0 * 60.0 + 40.0..23.0 * 60.0).contains(&ultima), "{ultima}");
    }
}

#[test]
fn en_un_mes_entre_vueltas_pasan_entre_12_y_28_minutos_salvo_por_una_pausa_o_el_cierre() {
    let (_, dias) = un_mes();
    for (plan, vueltas) in dias.values() {
        for i in 1..vueltas.len() {
            let espera = (vueltas[i] - vueltas[i - 1]).num_milliseconds() as f64 / 60_000.0;
            assert!(espera >= 12.0, "{espera}");
            let despues_de_una_pausa = plan.pausas.iter().any(|p| p.fin == vueltas[i]);
            if !despues_de_una_pausa && i != vueltas.len() - 1 {
                assert!(espera <= 28.0, "{espera}");
            }
        }
    }
}

#[test]
fn en_un_mes_hay_unas_cuantas_decenas_de_vueltas_por_dia_y_las_pausas_cambian() {
    let (_, dias) = un_mes();
    for (_, vueltas) in dias.values() {
        assert!((26..75).contains(&vueltas.len()), "{}", vueltas.len());
    }
    let inicios: std::collections::HashSet<_> = dias.values().map(|(plan, _)| plan.pausas[0].inicio.time()).collect();
    assert!(inicios.len() > 20);
}
