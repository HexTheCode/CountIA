//! Lectura de extractos en hoja de cálculo: Excel (`.xls`, `.xlsx`) y OpenDocument (`.ods`).
//!
//! Cada hoja se convierte en una tabla de textos y se analiza igual que un CSV
//! ([`super::csv::analizar_filas`]), así los perfiles de banco (columnas fijas, filas a saltar,
//! formatos de fecha…) funcionan igual. Si el libro tiene varias hojas, gana la que da más
//! movimientos.
//!
//! Excel guarda los números como coma flotante. Se convierten a texto aquí, en la frontera, con
//! como mucho 2 decimales y el separador decimal del perfil, y a partir de ahí el importe sigue
//! el camino de siempre hasta céntimos `i64`.

use super::Parseo;
use super::perfil::{ConfigPerfil, DecimalCfg};
use calamine::{Data, Reader};
use chrono::NaiveDate;
use std::cmp::Reverse;
use std::io::Cursor;

/// Cabecera de los ficheros OLE2 (Excel 97-2003, `.xls`).
const FIRMA_OLE2: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// Cabecera ZIP (`.xlsx`, `.ods`).
const FIRMA_ZIP: &[u8] = b"PK\x03\x04";

/// Texto con el que se juntan las celdas al mostrar una fila con error.
const UNIR: &str = " | ";

/// ¿Parece una hoja de cálculo? Se mira el contenido, no la extensión del fichero.
pub fn es_hoja_de_calculo(bytes: &[u8]) -> bool {
    bytes.starts_with(FIRMA_OLE2) || bytes.starts_with(FIRMA_ZIP)
}

#[derive(Debug, Clone, PartialEq)]
enum Celda {
    Vacia,
    Texto(String),
    Numero(f64),
    Fecha(NaiveDate),
}

#[derive(Debug)]
struct Hoja {
    nombre: String,
    /// `(nº de fila como la muestra Excel, celdas)`.
    filas: Vec<(usize, Vec<Celda>)>,
}

/// Libro ya leído, para probar varios perfiles sin volver a descomprimirlo.
#[derive(Debug)]
pub struct Libro {
    hojas: Vec<Hoja>,
}

impl Libro {
    pub fn leer(bytes: &[u8]) -> Result<Self, String> {
        let mut libro = calamine::open_workbook_auto_from_rs(Cursor::new(bytes))
            .map_err(|e| format!("No se ha podido abrir la hoja de cálculo ({e})."))?;
        let mut hojas = Vec::new();
        for nombre in libro.sheet_names() {
            let rango = libro
                .worksheet_range(&nombre)
                .map_err(|e| format!("No se ha podido leer la hoja «{nombre}» ({e})."))?;
            let primera = rango.start().map_or(0, |(fila, _)| fila as usize);
            let filas = rango
                .rows()
                .enumerate()
                .map(|(i, fila)| (primera + i + 1, fila.iter().map(convertir).collect()))
                .collect();
            hojas.push(Hoja { nombre, filas });
        }
        Ok(Self { hojas })
    }
}

fn convertir(d: &Data) -> Celda {
    match d {
        Data::Empty => Celda::Vacia,
        Data::String(s) => Celda::Texto(s.clone()),
        Data::Float(f) => Celda::Numero(*f),
        Data::Int(n) => Celda::Numero(*n as f64),
        Data::Bool(b) => Celda::Texto(if *b { "VERDADERO" } else { "FALSO" }.into()),
        Data::DateTime(dt) if dt.is_datetime() => match dt.as_datetime() {
            Some(f) => Celda::Fecha(f.date()),
            None => Celda::Numero(dt.as_f64()),
        },
        Data::DateTime(dt) => Celda::Numero(dt.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => Celda::Texto(s.clone()),
        Data::Error(e) => Celda::Texto(format!("#{e}")),
        // `Data` puede crecer en versiones futuras de calamine.
        #[allow(unreachable_patterns)]
        otro => Celda::Texto(otro.to_string()),
    }
}

/// Analiza el libro con un perfil: cada hoja como una tabla y se queda con la mejor.
pub fn analizar(libro: &Libro, cfg: &ConfigPerfil) -> Result<Parseo, String> {
    let mut mejor: Option<Parseo> = None;
    let mut errores = Vec::new();
    for hoja in &libro.hojas {
        let filas = hoja
            .filas
            .iter()
            .map(|(n, celdas)| (*n, celdas.iter().map(|c| a_texto(c, cfg)).collect()))
            .collect();
        let mut parseo = Parseo::default();
        match super::csv::analizar_filas(filas, cfg, UNIR, &mut parseo) {
            Ok(()) => {
                let es_mejor = mejor.as_ref().is_none_or(|m| {
                    (parseo.movimientos.len(), Reverse(parseo.errores.len()))
                        > (m.movimientos.len(), Reverse(m.errores.len()))
                });
                if es_mejor {
                    mejor = Some(parseo);
                }
            }
            Err(e) => errores.push(if libro.hojas.len() > 1 {
                format!("hoja «{}»: {e}", hoja.nombre)
            } else {
                e
            }),
        }
    }
    match mejor {
        Some(p) => Ok(p),
        None if errores.is_empty() => Err("la hoja de cálculo está vacía".into()),
        None => Err(errores.join("; ")),
    }
}

/// Texto de una celda tal como lo esperan los lectores de fechas e importes.
fn a_texto(c: &Celda, cfg: &ConfigPerfil) -> String {
    match c {
        Celda::Vacia => String::new(),
        Celda::Texto(s) => s.trim().to_string(),
        Celda::Numero(n) => numero_a_texto(*n, cfg.decimal),
        // Con el primer formato del perfil, para que el lector de fechas lo reconozca seguro.
        Celda::Fecha(f) => {
            let formato = cfg
                .formatos_fecha
                .first()
                .map_or("%d/%m/%Y", String::as_str);
            f.format(formato).to_string()
        }
    }
}

/// Los enteros van sin decimales (también sirven para referencias numéricas en el concepto) y
/// el resto con 2, sin separador de miles, para que no haya ambigüedad posible.
fn numero_a_texto(n: f64, decimal: DecimalCfg) -> String {
    let texto = if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{n:.0}")
    } else {
        format!("{n:.2}")
    };
    match decimal {
        DecimalCfg::Coma => texto.replace('.', ","),
        DecimalCfg::Auto | DecimalCfg::Punto => texto,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeros_a_texto() {
        assert_eq!(numero_a_texto(8620.93, DecimalCfg::Auto), "8620.93");
        assert_eq!(numero_a_texto(-5.0, DecimalCfg::Auto), "-5");
        assert_eq!(numero_a_texto(121.5, DecimalCfg::Auto), "121.50");
        assert_eq!(numero_a_texto(0.1 + 0.2, DecimalCfg::Auto), "0.30");
        assert_eq!(numero_a_texto(-1245.6, DecimalCfg::Coma), "-1245,60");
        assert_eq!(numero_a_texto(917408884.0, DecimalCfg::Auto), "917408884");
    }

    #[test]
    fn importes_convertidos_se_leen_bien() {
        use super::super::dinero::{Decimal, parsear_importe};
        for (n, cent) in [(8620.93, 862_093), (-5.0, -500), (121.5, 12_150), (0.07, 7)] {
            let t = numero_a_texto(n, DecimalCfg::Auto);
            assert_eq!(parsear_importe(&t, Decimal::Auto), Ok(cent), "{t}");
            let t = numero_a_texto(n, DecimalCfg::Coma);
            assert_eq!(parsear_importe(&t, Decimal::Coma), Ok(cent), "{t}");
        }
    }

    #[test]
    fn deteccion_por_contenido() {
        assert!(es_hoja_de_calculo(&[
            0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0
        ]));
        assert!(es_hoja_de_calculo(b"PK\x03\x04resto"));
        assert!(!es_hoja_de_calculo(b"fecha;concepto;importe"));
        assert!(Libro::leer(b"PK\x03\x04esto no es un zip").is_err());
    }
}
