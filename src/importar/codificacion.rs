//! Detección de codificación de los extractos.
//!
//! Orden: BOM (UTF-8 / UTF-16) → UTF-8 válido → Windows-1252 (superconjunto práctico de
//! ISO-8859-1, que es lo que exportan muchos bancos españoles).

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

/// Devuelve el texto decodificado (sin BOM) y el nombre de la codificación detectada.
pub fn decodificar(bytes: &[u8]) -> (String, &'static str) {
    if let Some((enc, largo_bom)) = Encoding::for_bom(bytes) {
        let (texto, _) = enc.decode_without_bom_handling(&bytes[largo_bom..]);
        let nombre = if enc == UTF_8 {
            "UTF-8 con BOM"
        } else {
            enc.name()
        };
        return (texto.into_owned(), nombre);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_owned(), "UTF-8"),
        Err(_) => {
            let (texto, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
            (texto.into_owned(), "Windows-1252")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_codificaciones() {
        assert_eq!(decodificar("añó".as_bytes()), ("añó".into(), "UTF-8"));

        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice("€uro".as_bytes());
        assert_eq!(decodificar(&bom), ("€uro".into(), "UTF-8 con BOM"));

        // "Operación 10€" en Windows-1252
        let w = b"Operaci\xf3n 10\x80";
        assert_eq!(decodificar(w), ("Operación 10€".into(), "Windows-1252"));

        // UTF-16 LE con BOM
        let u16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("ñ;1".encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        assert_eq!(decodificar(&u16).0, "ñ;1");
    }
}
