//! Normalización de texto para comparar conceptos.

/// Pasa a mayúsculas, quita tildes y diéresis y colapsa los espacios.
///
/// Se usa para la huella de deduplicación, las búsquedas y las reglas, de modo que
/// "Domiciliación  recibo" y "DOMICILIACION RECIBO" se consideran iguales.
pub fn normalizar(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut espacio_pendiente = false;
    for c in s.chars() {
        if c.is_whitespace() {
            espacio_pendiente = !out.is_empty();
            continue;
        }
        if espacio_pendiente {
            out.push(' ');
            espacio_pendiente = false;
        }
        for m in c.to_uppercase() {
            out.push(sin_tilde(m));
        }
    }
    out
}

fn sin_tilde(c: char) -> char {
    match c {
        'Á' | 'À' | 'Â' | 'Ä' | 'Ã' => 'A',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'O',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'Ñ' => 'N',
        'Ç' => 'C',
        'º' | 'ª' => '.',
        otro => otro,
    }
}

/// Quita tildes y diéresis conservando mayúsculas/minúsculas y el resto de caracteres
/// (se usa con las expresiones regulares, donde cambiar `\d` por `\D` las rompería).
pub fn quitar_tildes(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_lowercase() {
                let m = sin_tilde(c.to_uppercase().next().unwrap_or(c));
                if m.is_alphabetic() {
                    m.to_lowercase().next().unwrap_or(m)
                } else {
                    c
                }
            } else {
                sin_tilde(c)
            }
        })
        .collect()
}

/// Igual que [`normalizar`] pero en minúsculas (para comparar cabeceras).
pub fn normalizar_min(s: &str) -> String {
    normalizar(s).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normaliza() {
        assert_eq!(
            normalizar("  Domiciliación   recibo\tAÑO  "),
            "DOMICILIACION RECIBO ANO"
        );
        assert_eq!(normalizar("pingüino"), "PINGUINO");
        assert_eq!(normalizar(""), "");
        assert_eq!(normalizar_min("Fecha Operación"), "fecha operacion");
        assert_eq!(
            quitar_tildes(r"Tráfico\d+ CAMIÓN ñ"),
            r"Trafico\d+ CAMION n"
        );
    }
}
