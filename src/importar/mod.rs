//! Importación de extractos bancarios (CSV, hoja de cálculo y XML).
//!
//! Flujo: bytes → detección de formato (hoja de cálculo por su firma; si no, se decodifica el
//! texto con [`codificacion::decodificar`] y se distingue XML de CSV) → se prueba cada perfil
//! de banco compatible y gana el que obtiene más movimientos válidos → [`asignar_huellas`].
//! El guardado en la BD está en [`guardar`].

pub mod codificacion;
pub mod csv;
pub mod dinero;
pub mod excel;
pub mod fecha;
pub mod guardar;
pub mod perfil;
pub mod xml;

use chrono::NaiveDate;
use perfil::{FormatoPerfil, Perfil};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// Movimiento leído de un extracto (todavía sin guardar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Movimiento {
    /// Fila (CSV) o número de registro (XML) en el fichero original, para los mensajes.
    pub fila: usize,
    pub fecha: NaiveDate,
    pub concepto: String,
    pub importe_cent: i64,
    pub saldo_cent: Option<i64>,
    #[serde(skip)]
    pub huella: String,
}

/// Fila que parece un movimiento pero no se ha podido leer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorFila {
    pub fila: usize,
    pub motivo: String,
    pub contenido: String,
}

/// Resultado de leer un fichero con un perfil concreto.
#[derive(Debug, Default)]
pub struct Parseo {
    pub movimientos: Vec<Movimiento>,
    pub errores: Vec<ErrorFila>,
    /// Filas descartadas por no ser movimientos (cabeceras, pies, líneas en blanco con texto…).
    pub ignoradas: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Formato {
    Csv,
    Xml,
    /// Hoja de cálculo: Excel (`.xls`, `.xlsx`) u OpenDocument (`.ods`).
    Excel,
}

#[derive(Debug)]
pub struct Analisis {
    pub formato: Formato,
    /// Codificación del texto; vacía en las hojas de cálculo.
    pub codificacion: &'static str,
    pub perfil: String,
    pub movimientos: Vec<Movimiento>,
    pub errores: Vec<ErrorFila>,
    pub ignoradas: usize,
}

/// Lee un extracto con el perfil que mejor encaje.
///
/// Devuelve `Err` con un mensaje para el usuario si el fichero no se puede interpretar.
pub fn analizar(bytes: &[u8], perfiles: &[Perfil]) -> Result<Analisis, String> {
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Err("El fichero está vacío.".into());
    }
    // Una hoja de cálculo se lee una sola vez y se prueba con cada perfil.
    let (formato, texto, libro, codificacion) = if excel::es_hoja_de_calculo(bytes) {
        let libro = excel::Libro::leer(bytes)?;
        (Formato::Excel, String::new(), Some(libro), "")
    } else {
        let (texto, codificacion) = codificacion::decodificar(bytes);
        let formato = if texto.trim_start().starts_with('<') {
            Formato::Xml
        } else {
            Formato::Csv
        };
        (formato, texto, None, codificacion)
    };

    let mut mejor: Option<(Parseo, &Perfil)> = None;
    let mut motivos = Vec::new();
    for p in perfiles {
        let compatible = matches!(
            (p.formato, formato),
            (FormatoPerfil::Auto, _)
                | (FormatoPerfil::Csv, Formato::Csv)
                | (FormatoPerfil::Xml, Formato::Xml)
                | (FormatoPerfil::Excel, Formato::Excel)
        );
        if !compatible {
            continue;
        }
        let r = match (formato, &libro) {
            (Formato::Excel, Some(libro)) => excel::analizar(libro, &p.config),
            (Formato::Xml, _) => xml::analizar(&texto, &p.config),
            _ => csv::analizar(&texto, &p.config),
        };
        match r {
            Ok(parseo) => {
                let es_mejor = mejor.as_ref().is_none_or(|(m, _)| {
                    (
                        parseo.movimientos.len(),
                        std::cmp::Reverse(parseo.errores.len()),
                    ) > (m.movimientos.len(), std::cmp::Reverse(m.errores.len()))
                });
                if es_mejor {
                    mejor = Some((parseo, p));
                }
            }
            Err(m) => motivos.push(format!("{}: {m}", p.nombre)),
        }
    }

    let Some((mut parseo, perfil)) =
        mejor.filter(|(p, _)| !p.movimientos.is_empty() || !p.errores.is_empty())
    else {
        let mut msg = String::from("No se ha encontrado ningún movimiento en el fichero.");
        if !motivos.is_empty() {
            msg.push_str(" Detalle: ");
            msg.push_str(&motivos.join("; "));
        }
        return Err(msg);
    };
    asignar_huellas(&mut parseo.movimientos);
    Ok(Analisis {
        formato,
        codificacion,
        perfil: perfil.nombre.clone(),
        movimientos: parseo.movimientos,
        errores: parseo.errores,
        ignoradas: parseo.ignoradas,
    })
}

/// Calcula la huella de deduplicación de cada movimiento:
/// `sha256(fecha | concepto normalizado | importe | saldo | n)`, donde `n` es el número de
/// veces que ya ha aparecido un movimiento idéntico **en el mismo fichero**.
///
/// Gracias a `n`, dos movimientos legítimamente idénticos (mismo día, concepto e importe, y
/// sin saldo que los distinga) no se pierden, y reimportar el fichero o uno solapado sigue
/// sin duplicar nada.
pub fn asignar_huellas(movs: &mut [Movimiento]) {
    let mut vistos: HashMap<String, u32> = HashMap::new();
    for m in movs {
        let base = format!(
            "{}|{}|{}|{}",
            m.fecha,
            crate::texto::normalizar(&m.concepto),
            m.importe_cent,
            m.saldo_cent.map(|s| s.to_string()).unwrap_or_default()
        );
        let n = vistos.entry(base.clone()).or_insert(0);
        m.huella = hex::encode(Sha256::digest(format!("{base}|{n}").as_bytes()));
        *n += 1;
    }
}

/// SHA-256 en hexadecimal (para registrar el fichero importado).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
