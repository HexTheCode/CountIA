//! Importes en céntimos (`i64`). Nunca se usa `f64`.

/// Separador decimal del extracto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decimal {
    /// `1.234,56` (lo habitual en España).
    Coma,
    /// `1,234.56` o `1234.56` (XML, formatos internacionales).
    Punto,
    /// Se deduce de cada valor: si aparecen `.` y `,` el último es el decimal; si solo hay `,` es
    /// decimal; si solo hay `.` seguido de exactamente 3 cifras es de miles (formato español).
    Auto,
}

/// Convierte un importe en texto a céntimos.
///
/// Admite símbolo `€`/`EUR`, signo delante o detrás (`12,50-`), paréntesis para negativos y
/// espacios (también no separables) como separador de miles.
pub fn parsear_importe(entrada: &str, decimal: Decimal) -> Result<i64, String> {
    let error = || format!("importe no válido: «{}»", entrada.trim());
    let mut s: String = entrada
        .trim()
        .trim_end_matches("EUR")
        .trim_end_matches("eur")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\u{a0}' && *c != '\'')
        .collect();
    if s.is_empty() {
        return Err("importe vacío".into());
    }

    let mut negativo = false;
    if s.starts_with('(') && s.ends_with(')') {
        negativo = true;
        s = s[1..s.len() - 1].to_string();
    }
    if let Some(r) = s.strip_prefix('-') {
        negativo = !negativo;
        s = r.to_string();
    } else if let Some(r) = s.strip_prefix('+') {
        s = r.to_string();
    } else if let Some(r) = s.strip_suffix('-') {
        negativo = !negativo;
        s = r.to_string();
    }
    if s.is_empty()
        || !s
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return Err(error());
    }

    let sep_decimal = match decimal {
        Decimal::Coma => Some(','),
        Decimal::Punto => Some('.'),
        Decimal::Auto => deducir_decimal(&s),
    };

    let (entera, fraccion) = match sep_decimal.and_then(|d| s.rfind(d).map(|i| (d, i))) {
        Some((_, i)) => (&s[..i], &s[i + 1..]),
        None => (s.as_str(), ""),
    };
    let sep_miles = match sep_decimal {
        Some(',') => '.',
        Some(_) => ',',
        None => {
            if s.contains(',') {
                ','
            } else {
                '.'
            }
        }
    };

    // La parte entera solo puede contener cifras y separadores de miles en grupos de 3.
    if entera.contains(sep_decimal.unwrap_or('\0')) {
        return Err(error());
    }
    let grupos: Vec<&str> = entera.split(sep_miles).collect();
    if grupos.len() > 1
        && (grupos[0].is_empty() || grupos[0].len() > 3 || grupos[1..].iter().any(|g| g.len() != 3))
    {
        return Err(error());
    }
    let digitos_enteros: String = grupos.concat();
    if digitos_enteros.is_empty() && fraccion.is_empty() {
        return Err(error());
    }
    if !digitos_enteros.chars().all(|c| c.is_ascii_digit())
        || !fraccion.chars().all(|c| c.is_ascii_digit())
    {
        return Err(error());
    }

    // Se admiten más de 2 decimales solo si los sobrantes son ceros (p. ej. "12.5000").
    let (frac2, resto) = if fraccion.len() > 2 {
        fraccion.split_at(2)
    } else {
        (fraccion, "")
    };
    if resto.chars().any(|c| c != '0') {
        return Err(format!(
            "importe con más de 2 decimales: «{}»",
            entrada.trim()
        ));
    }
    let euros: i64 = if digitos_enteros.is_empty() {
        0
    } else {
        digitos_enteros.parse().map_err(|_| error())?
    };
    let cent: i64 = match frac2.len() {
        0 => 0,
        1 => frac2.parse::<i64>().map_err(|_| error())? * 10,
        _ => frac2.parse().map_err(|_| error())?,
    };
    let total = euros
        .checked_mul(100)
        .and_then(|v| v.checked_add(cent))
        .ok_or_else(error)?;
    Ok(if negativo { -total } else { total })
}

fn deducir_decimal(s: &str) -> Option<char> {
    match (s.rfind('.'), s.rfind(',')) {
        (Some(p), Some(c)) => Some(if p > c { '.' } else { ',' }),
        (None, Some(_)) => Some(','),
        (Some(p), None) => {
            let tras = s.len() - p - 1;
            let puntos = s.matches('.').count();
            if tras == 3 || puntos > 1 {
                None // "1.234" o "1.234.567": miles
            } else {
                Some('.')
            }
        }
        (None, None) => None,
    }
}

/// Formatea céntimos al estilo español sin separador de miles (`-1234,56`), que Excel en
/// español interpreta como número.
pub fn formatear_excel(cent: i64) -> String {
    let signo = if cent < 0 { "-" } else { "" };
    let abs = cent.unsigned_abs();
    format!("{signo}{},{:02}", abs / 100, abs % 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Decimal::*;

    #[test]
    fn formato_espanol() {
        assert_eq!(parsear_importe("1.234,56", Coma), Ok(123456));
        assert_eq!(parsear_importe("-1.234,56", Coma), Ok(-123456));
        assert_eq!(parsear_importe("12,5", Coma), Ok(1250));
        assert_eq!(parsear_importe("12", Coma), Ok(1200));
        assert_eq!(parsear_importe("0,07", Coma), Ok(7));
        assert_eq!(parsear_importe("1.234.567,00 €", Coma), Ok(123456700));
        assert_eq!(parsear_importe(" 28,87 EUR ", Coma), Ok(2887));
        assert_eq!(parsear_importe("1 234,56", Coma), Ok(123456));
        assert_eq!(parsear_importe("1\u{a0}234,56", Coma), Ok(123456));
    }

    #[test]
    fn signos() {
        assert_eq!(parsear_importe("12,50-", Coma), Ok(-1250));
        assert_eq!(parsear_importe("(12,50)", Coma), Ok(-1250));
        assert_eq!(parsear_importe("+12,50", Coma), Ok(1250));
        assert_eq!(parsear_importe("-0,01", Coma), Ok(-1));
    }

    #[test]
    fn formato_punto() {
        assert_eq!(parsear_importe("1234.56", Punto), Ok(123456));
        assert_eq!(parsear_importe("1,234.56", Punto), Ok(123456));
        assert_eq!(parsear_importe("-0.5", Punto), Ok(-50));
        assert_eq!(parsear_importe("12.5000", Punto), Ok(1250));
    }

    #[test]
    fn automatico() {
        assert_eq!(parsear_importe("1.234,56", Auto), Ok(123456));
        assert_eq!(parsear_importe("1,234.56", Auto), Ok(123456));
        assert_eq!(parsear_importe("12,50", Auto), Ok(1250));
        assert_eq!(parsear_importe("12.50", Auto), Ok(1250));
        assert_eq!(parsear_importe("1.234", Auto), Ok(123400));
        assert_eq!(parsear_importe("1.234.567", Auto), Ok(123456700));
        assert_eq!(parsear_importe("-45", Auto), Ok(-4500));
    }

    #[test]
    fn errores() {
        for malo in [
            "",
            "abc",
            "12,345",
            "1.23,45",
            "12,3,4",
            "--5",
            "12.345,678",
            "1.2345,00",
            ",",
            "€",
            "TOTAL",
        ] {
            assert!(
                parsear_importe(malo, Coma).is_err(),
                "debería fallar: {malo:?}"
            );
        }
        assert!(parsear_importe("99999999999999999999", Coma).is_err());
    }

    #[test]
    fn excel() {
        assert_eq!(formatear_excel(123456), "1234,56");
        assert_eq!(formatear_excel(-5), "-0,05");
        assert_eq!(formatear_excel(0), "0,00");
    }
}
