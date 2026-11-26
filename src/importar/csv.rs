//! Lectura de extractos CSV.

use super::dinero::{Decimal, parsear_importe};
use super::fecha::parsear_fecha;
use super::perfil::{Columnas, ConfigPerfil};
use super::{ErrorFila, Movimiento, Parseo};
use crate::texto::normalizar_min;
use chrono::NaiveDate;

/// Filas iniciales en las que se busca la cabecera.
const MAX_FILAS_CABECERA: usize = 40;
const SEPARADORES: [char; 4] = [';', '\t', ',', '|'];

/// Índices de columna (desde 0).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cols {
    fecha: usize,
    concepto: Option<usize>,
    extra: Vec<usize>,
    importe: Option<usize>,
    cargo: Option<usize>,
    abono: Option<usize>,
    saldo: Option<usize>,
}

pub fn analizar(texto: &str, cfg: &ConfigPerfil) -> Result<Parseo, String> {
    let sep = cfg.separador.unwrap_or_else(|| detectar_separador(texto));
    if !sep.is_ascii() {
        return Err(format!("separador no válido: {sep:?}"));
    }

    let mut parseo = Parseo::default();
    // Nº de línea a partir del byte de inicio. Con CRLF el crate csv sitúa el inicio del
    // registro en el `\n` anterior (y su contador de líneas se desfasa), de ahí el `<=`.
    let saltos: Vec<usize> = texto.match_indices('\n').map(|(i, _)| i).collect();
    let linea_de = |byte: u64| saltos.partition_point(|&i| (i as u64) <= byte) + 1;
    let mut filas: Vec<(usize, Vec<String>)> = Vec::new();
    let mut lector = ::csv::ReaderBuilder::new()
        .delimiter(sep as u8)
        .has_headers(false)
        .flexible(true)
        .trim(::csv::Trim::All)
        .from_reader(texto.as_bytes());
    for r in lector.records() {
        match r {
            Ok(rec) => {
                let linea = rec.position().map_or(0, |p| linea_de(p.byte()));
                filas.push((linea, rec.iter().map(str::to_string).collect()));
            }
            Err(e) => parseo.errores.push(ErrorFila {
                fila: e.position().map_or(0, |p| linea_de(p.byte())),
                motivo: format!("línea CSV mal formada: {e}"),
                contenido: String::new(),
            }),
        }
    }

    analizar_filas(filas, cfg, &sep.to_string(), &mut parseo)?;
    Ok(parseo)
}

/// Analiza una tabla ya separada en celdas de texto: `(nº de fila en el fichero, celdas)`.
/// La usan el CSV y las hojas de cálculo (ver [`super::excel`]). `unir` es el texto con el que
/// se juntan las celdas para mostrar el contenido de una fila con error.
pub(super) fn analizar_filas(
    filas: Vec<(usize, Vec<String>)>,
    cfg: &ConfigPerfil,
    unir: &str,
    parseo: &mut Parseo,
) -> Result<(), String> {
    let fin = filas.len().saturating_sub(cfg.saltar_fin);
    let inicio_util = cfg.saltar_inicio.min(fin);
    parseo.ignoradas += filas.len() - (fin - inicio_util);
    let filas = &filas[inicio_util..fin];

    let (primera_dato, cols) = match columnas_fijas(&cfg.columnas)? {
        Some(c) => (0, c),
        None => {
            let (i, c) = detectar_cabecera(filas)
                .ok_or("no se ha encontrado la fila de cabecera (Fecha, Concepto, Importe…)")?;
            (i + 1, c)
        }
    };
    parseo.ignoradas += primera_dato;

    let decimal: Decimal = cfg.decimal.into();
    for (linea, celdas) in &filas[primera_dato..] {
        if celdas.iter().all(|c| c.is_empty()) {
            continue;
        }
        match leer_fila(celdas, &cols, decimal, &cfg.formatos_fecha) {
            Fila::Movimiento {
                fecha,
                concepto,
                importe_cent,
                saldo_cent,
            } => parseo.movimientos.push(Movimiento {
                fila: *linea,
                fecha,
                concepto,
                importe_cent,
                saldo_cent,
                huella: String::new(),
            }),
            Fila::Ignorar => parseo.ignoradas += 1,
            Fila::Error(motivo) => parseo.errores.push(ErrorFila {
                fila: *linea,
                motivo,
                contenido: celdas.join(unir),
            }),
        }
    }
    Ok(())
}

enum Fila {
    Movimiento {
        fecha: NaiveDate,
        concepto: String,
        importe_cent: i64,
        saldo_cent: Option<i64>,
    },
    Ignorar,
    Error(String),
}

fn leer_fila(celdas: &[String], cols: &Cols, decimal: Decimal, formatos: &[String]) -> Fila {
    let celda = |i: usize| celdas.get(i).map_or("", |s| s.trim());

    let texto_fecha = celda(cols.fecha);
    let fecha = parsear_fecha(texto_fecha, formatos);
    let importe = match cols.importe {
        Some(i) => parsear_importe(celda(i), decimal),
        None => importe_cargo_abono(
            cols.cargo.map_or("", celda),
            cols.abono.map_or("", celda),
            decimal,
        ),
    };

    let (fecha, importe_cent) = match (fecha, importe) {
        (Some(f), Ok(i)) => (f, i),
        // Ni fecha ni importe: cabecera repetida, pie, título… no es un movimiento.
        (None, Err(_)) => return Fila::Ignorar,
        // Una celda de fecha sin ninguna cifra ("Total", "Saldo final") tampoco lo es.
        (None, Ok(_)) if !texto_fecha.chars().any(|c| c.is_ascii_digit()) => {
            return Fila::Ignorar;
        }
        (None, Ok(_)) => return Fila::Error(format!("fecha no válida: «{texto_fecha}»")),
        (Some(_), Err(e)) => return Fila::Error(e),
    };

    let saldo_cent = match cols.saldo.map(celda) {
        None | Some("") => None,
        Some(t) => match parsear_importe(t, decimal) {
            Ok(v) => Some(v),
            Err(e) => return Fila::Error(format!("saldo: {e}")),
        },
    };

    let partes: Vec<&str> = cols
        .concepto
        .iter()
        .chain(cols.extra.iter())
        .map(|&i| celda(i))
        .filter(|s| !s.is_empty())
        .collect();
    let concepto = if partes.is_empty() {
        "(sin concepto)".to_string()
    } else {
        partes.join(" ")
    };

    Fila::Movimiento {
        fecha,
        concepto,
        importe_cent,
        saldo_cent,
    }
}

/// Importe a partir de columnas separadas de cargo y abono (los cargos pueden venir en
/// positivo o en negativo; siempre se guardan como gasto).
fn importe_cargo_abono(cargo: &str, abono: &str, decimal: Decimal) -> Result<i64, String> {
    if cargo.is_empty() && abono.is_empty() {
        return Err("importe vacío".into());
    }
    let c = if cargo.is_empty() {
        0
    } else {
        parsear_importe(cargo, decimal)?.abs()
    };
    let a = if abono.is_empty() {
        0
    } else {
        parsear_importe(abono, decimal)?.abs()
    };
    Ok(a - c)
}

fn columnas_fijas(c: &Columnas) -> Result<Option<Cols>, String> {
    let Some(fecha) = c.fecha else {
        return Ok(None);
    };
    let idx = |n: usize| {
        n.checked_sub(1)
            .ok_or_else(|| "las columnas del perfil se numeran desde 1".to_string())
    };
    let opt = |o: Option<usize>| o.map(idx).transpose();
    let cols = Cols {
        fecha: idx(fecha)?,
        concepto: opt(c.concepto)?,
        extra: c
            .concepto_extra
            .iter()
            .map(|&n| idx(n))
            .collect::<Result<_, _>>()?,
        importe: opt(c.importe)?,
        cargo: opt(c.cargo)?,
        abono: opt(c.abono)?,
        saldo: opt(c.saldo)?,
    };
    if cols.importe.is_none() && cols.cargo.is_none() && cols.abono.is_none() {
        return Err("el perfil no indica la columna de importe (o de cargo/abono)".into());
    }
    Ok(Some(cols))
}

fn detectar_cabecera(filas: &[(usize, Vec<String>)]) -> Option<(usize, Cols)> {
    filas
        .iter()
        .take(MAX_FILAS_CABECERA)
        .enumerate()
        .find_map(|(i, (_, celdas))| detectar_columnas(celdas).map(|c| (i, c)))
}

const CARGO: &[&str] = &[
    "cargo",
    "cargos",
    "debe",
    "debito",
    "gasto",
    "gastos",
    "salida",
    "salidas",
    "reintegro",
];
const ABONO: &[&str] = &[
    "abono", "abonos", "haber", "credito", "ingreso", "ingresos", "entrada", "entradas",
];
const IMPORTE: &[&str] = &["importe", "cantidad", "amount", "monto"];
const CONCEPTO: &[&str] = &[
    "concepto",
    "descripcion",
    "description",
    "detalle",
    "movimiento",
    "operacion",
];
const SALDO: &[&str] = &["saldo", "balance", "disponible"];

/// Reconoce una fila de cabecera por los nombres de sus columnas.
fn detectar_columnas(celdas: &[String]) -> Option<Cols> {
    let mut fechas: Vec<(usize, String)> = Vec::new();
    let (mut concepto, mut importe, mut cargo, mut abono, mut saldo) =
        (None, None, None, None, None);
    for (i, c) in celdas.iter().enumerate() {
        let n = normalizar_min(c);
        if n.is_empty() {
            continue;
        }
        let primera = n.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
        if n.contains("fecha") || primera == "date" || n.starts_with("f.") {
            fechas.push((i, n));
        } else if SALDO.iter().any(|s| n.contains(s)) {
            saldo.get_or_insert(i);
        } else if CARGO.contains(&primera) {
            cargo.get_or_insert(i);
        } else if ABONO.contains(&primera) {
            abono.get_or_insert(i);
        } else if IMPORTE.iter().any(|s| n.contains(s)) {
            importe.get_or_insert(i);
        } else if CONCEPTO.iter().any(|s| n.contains(s)) {
            concepto.get_or_insert(i);
        }
    }
    // Se prefiere la fecha de operación a la fecha valor.
    let fecha = fechas
        .iter()
        .find(|(_, n)| !n.contains("valor"))
        .or(fechas.first())
        .map(|(i, _)| *i)?;
    if concepto.is_none() || (importe.is_none() && cargo.is_none() && abono.is_none()) {
        return None;
    }
    // Con columna de importe única se ignoran cargo/abono.
    let (cargo, abono) = if importe.is_some() {
        (None, None)
    } else {
        (cargo, abono)
    };
    Some(Cols {
        fecha,
        concepto,
        extra: Vec::new(),
        importe,
        cargo,
        abono,
        saldo,
    })
}

/// Elige el separador cuyo número de apariciones por línea es más constante.
fn detectar_separador(texto: &str) -> char {
    let lineas: Vec<&str> = texto
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(60)
        .collect();
    let mut mejor = (';', 0usize);
    for sep in SEPARADORES {
        let mut frecuencias: std::collections::HashMap<usize, usize> = Default::default();
        for l in &lineas {
            let n = contar_fuera_de_comillas(l, sep);
            if n > 0 {
                *frecuencias.entry(n).or_default() += 1;
            }
        }
        let moda = frecuencias.values().copied().max().unwrap_or(0);
        if moda > mejor.1 {
            mejor = (sep, moda);
        }
    }
    mejor.0
}

fn contar_fuera_de_comillas(linea: &str, sep: char) -> usize {
    let mut en_comillas = false;
    linea
        .chars()
        .filter(|&c| {
            if c == '"' {
                en_comillas = !en_comillas;
            }
            c == sep && !en_comillas
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> ConfigPerfil {
        ConfigPerfil::default()
    }

    #[test]
    fn separadores() {
        assert_eq!(
            detectar_separador("Fecha;Concepto;Importe\n01/01/2026;A, B;1,00\n"),
            ';'
        );
        assert_eq!(detectar_separador("a\tb\tc\n1\t2\t3\n"), '\t');
        assert_eq!(
            detectar_separador("Fecha,Concepto,Importe\n01/01/2026,\"A; B\",\"1,00\"\n"),
            ','
        );
    }

    #[test]
    fn cabecera_con_fecha_valor_y_cargo_abono() {
        let c = detectar_columnas(&[
            "F. Valor".into(),
            "Fecha Operación".into(),
            "Descripción".into(),
            "Cargo".into(),
            "Abono".into(),
            "Saldo".into(),
        ])
        .unwrap();
        assert_eq!(c.fecha, 1);
        assert_eq!(c.concepto, Some(2));
        assert_eq!(
            (c.importe, c.cargo, c.abono, c.saldo),
            (None, Some(3), Some(4), Some(5))
        );
        assert!(detectar_columnas(&["Cuenta".into(), "ES00 0000".into()]).is_none());
    }

    #[test]
    fn filas_basura_y_errores() {
        let t = "\
Extracto de movimientos
Cuenta;ES00 0000 0000 0000 0000
Fecha;Concepto;Importe;Saldo
03/11/2026;BIZUM DE ANA;25,00;1.025,00
04/11/2026;RECIBO LUZ;-1.000,50;24,50
05/11/2026;ERROR IMPORTE;abc;24,50
31/13/2026;ERROR FECHA;10,00;34,50
Total;;-975,50;
Saldo final;;;24,50
";
        let p = analizar(t, &cfg()).unwrap();
        assert_eq!(p.movimientos.len(), 2);
        assert_eq!(p.movimientos[1].importe_cent, -100050);
        assert_eq!(p.movimientos[1].saldo_cent, Some(2450));
        assert_eq!(p.movimientos[0].fila, 4);
        assert_eq!(p.errores.len(), 2, "{:?}", p.errores);
        assert_eq!(p.errores[0].fila, 6);
        assert!(p.errores[0].motivo.contains("importe"));
        assert!(p.errores[1].motivo.contains("fecha"));
        assert_eq!(p.ignoradas, 5);
    }

    #[test]
    fn columnas_fijas_sin_cabecera() {
        let mut c = cfg();
        c.separador = Some('|');
        c.columnas = Columnas {
            fecha: Some(1),
            concepto: Some(2),
            concepto_extra: vec![3],
            importe: Some(4),
            ..Default::default()
        };
        let p = analizar("2026-01-02|TASA|DGT|-28,87\n", &c).unwrap();
        assert_eq!(p.movimientos[0].concepto, "TASA DGT");
        assert_eq!(p.movimientos[0].importe_cent, -2887);

        c.columnas.importe = None;
        assert!(analizar("x", &c).is_err());
    }

    #[test]
    fn sin_cabecera_detectable() {
        assert!(analizar("hola;adios\n1;2\n", &cfg()).is_err());
    }
}
