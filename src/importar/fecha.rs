//! Fechas de los extractos.

use chrono::{Datelike, NaiveDate};

/// Formatos probados por defecto, en orden. Día antes que mes, como en España.
pub const FORMATOS_POR_DEFECTO: &[&str] = &[
    "%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y", "%Y-%m-%d", "%Y/%m/%d", "%d/%m/%y", "%d-%m-%y", "%Y%m%d",
];

/// Interpreta una fecha probando los formatos dados (o los de por defecto si la lista está
/// vacía). Ignora la hora si viene detrás (`03/11/2026 10:15`, `2026-11-03T10:15:00`).
pub fn parsear_fecha(entrada: &str, formatos: &[String]) -> Option<NaiveDate> {
    let s = entrada.trim();
    let s = s.split(['T', ' ']).next().unwrap_or(s);
    if s.is_empty() {
        return None;
    }
    let probar = |f: &str| {
        NaiveDate::parse_from_str(s, f)
            .ok()
            .filter(|d| (1990..=2100).contains(&d.year()))
    };
    if formatos.is_empty() {
        FORMATOS_POR_DEFECTO.iter().find_map(|f| probar(f))
    } else {
        formatos.iter().find_map(|f| probar(f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, dia: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(a, m, dia)
    }

    #[test]
    fn formatos() {
        assert_eq!(parsear_fecha("03/11/2026", &[]), d(2026, 11, 3));
        assert_eq!(parsear_fecha("3/1/2026", &[]), d(2026, 1, 3));
        assert_eq!(parsear_fecha("03-11-2026", &[]), d(2026, 11, 3));
        assert_eq!(parsear_fecha("2026-11-03", &[]), d(2026, 11, 3));
        assert_eq!(
            parsear_fecha("2026-11-03T10:00:00+01:00", &[]),
            d(2026, 11, 3)
        );
        assert_eq!(parsear_fecha("03/11/2026 10:15", &[]), d(2026, 11, 3));
        assert_eq!(parsear_fecha("03/11/26", &[]), d(2026, 11, 3));
        assert_eq!(parsear_fecha("20261103", &[]), d(2026, 11, 3));
    }

    #[test]
    fn invalidas() {
        for m in ["", "Fecha", "31/02/2026", "TOTAL", "12,50", "1234"] {
            assert_eq!(parsear_fecha(m, &[]), None, "{m}");
        }
    }

    #[test]
    fn formato_explicito() {
        let f = vec!["%m/%d/%Y".to_string()];
        assert_eq!(parsear_fecha("11/03/2026", &f), d(2026, 11, 3));
    }
}
