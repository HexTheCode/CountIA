//! Totales por categoría y por mes, y exportación a CSV para Excel.

use crate::importar::dinero::formatear_excel;
use crate::movimientos::{Fila, Filtro};
use anyhow::Result;
use rusqlite::{Connection, params_from_iter};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Totales {
    pub ingresos_cent: i64,
    pub gastos_cent: i64,
    pub neto_cent: i64,
    pub n: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PorCategoria {
    /// `None` = "Sin clasificar".
    pub categoria_id: Option<i64>,
    pub nombre: String,
    pub color: String,
    #[serde(flatten)]
    pub totales: Totales,
}

#[derive(Debug, Clone, Serialize)]
pub struct PorMes {
    /// `AAAA-MM`
    pub mes: String,
    #[serde(flatten)]
    pub totales: Totales,
}

#[derive(Debug, Clone, Serialize)]
pub struct Celda {
    pub mes: String,
    pub categoria_id: Option<i64>,
    pub neto_cent: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resumen {
    pub totales: Totales,
    pub por_categoria: Vec<PorCategoria>,
    pub por_mes: Vec<PorMes>,
    /// Neto por mes y categoría (para la tabla cruzada).
    pub matriz: Vec<Celda>,
}

const AGREGADOS: &str = "
    COALESCE(SUM(CASE WHEN m.importe_cent > 0 THEN m.importe_cent END), 0),
    COALESCE(SUM(CASE WHEN m.importe_cent < 0 THEN m.importe_cent END), 0),
    COUNT(*)";

fn totales(r: &rusqlite::Row<'_>, desde: usize) -> rusqlite::Result<Totales> {
    let ingresos: i64 = r.get(desde)?;
    let gastos: i64 = r.get(desde + 1)?;
    Ok(Totales {
        ingresos_cent: ingresos,
        gastos_cent: gastos,
        neto_cent: ingresos + gastos,
        n: r.get(desde + 2)?,
    })
}

pub const NOMBRE_SIN_CLASIFICAR: &str = "Sin clasificar";
const COLOR_SIN_CLASIFICAR: &str = "#9ca3af";

pub fn calcular(conn: &Connection, f: &Filtro) -> Result<Resumen> {
    let (w, p) = f.sql()?;

    let total = conn.query_row(
        &format!("SELECT {AGREGADOS} FROM movimientos m {w}"),
        params_from_iter(p.iter()),
        |r| totales(r, 0),
    )?;

    let mut st = conn.prepare(&format!(
        "SELECT m.categoria_id, c.nombre, c.color, {AGREGADOS}
         FROM movimientos m LEFT JOIN categorias c ON c.id = m.categoria_id {w}
         GROUP BY m.categoria_id
         ORDER BY (COALESCE(SUM(CASE WHEN m.importe_cent > 0 THEN m.importe_cent END), 0)
                 - COALESCE(SUM(CASE WHEN m.importe_cent < 0 THEN m.importe_cent END), 0)) DESC"
    ))?;
    let por_categoria = st
        .query_map(params_from_iter(p.iter()), |r| {
            Ok(PorCategoria {
                categoria_id: r.get(0)?,
                nombre: r
                    .get::<_, Option<String>>(1)?
                    .unwrap_or_else(|| NOMBRE_SIN_CLASIFICAR.into()),
                color: r
                    .get::<_, Option<String>>(2)?
                    .unwrap_or_else(|| COLOR_SIN_CLASIFICAR.into()),
                totales: totales(r, 3)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    let mut st = conn.prepare(&format!(
        "SELECT substr(m.fecha, 1, 7) AS mes, {AGREGADOS}
         FROM movimientos m {w} GROUP BY mes ORDER BY mes"
    ))?;
    let por_mes = st
        .query_map(params_from_iter(p.iter()), |r| {
            Ok(PorMes {
                mes: r.get(0)?,
                totales: totales(r, 1)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    let mut st = conn.prepare(&format!(
        "SELECT substr(m.fecha, 1, 7) AS mes, m.categoria_id, SUM(m.importe_cent)
         FROM movimientos m {w} GROUP BY mes, m.categoria_id ORDER BY mes"
    ))?;
    let matriz = st
        .query_map(params_from_iter(p.iter()), |r| {
            Ok(Celda {
                mes: r.get(0)?,
                categoria_id: r.get(1)?,
                neto_cent: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(Resumen {
        totales: total,
        por_categoria,
        por_mes,
        matriz,
    })
}

/// CSV para Excel en español: separador `;`, UTF-8 con BOM, fechas `dd/mm/aaaa` e importes
/// con coma decimal y sin separador de miles (Excel los reconoce como números).
pub fn exportar_csv(filas: &[Fila]) -> Result<Vec<u8>> {
    let mut salida = vec![0xEF, 0xBB, 0xBF];
    {
        let mut w = csv::WriterBuilder::new()
            .delimiter(b';')
            .terminator(csv::Terminator::CRLF)
            .from_writer(&mut salida);
        w.write_record([
            "Fecha",
            "Concepto",
            "Categoría",
            "Importe",
            "Saldo",
            "Clasificación",
            "Nota",
        ])?;
        for f in filas {
            let fecha = match f.fecha.split('-').collect::<Vec<_>>().as_slice() {
                [a, m, d] => format!("{d}/{m}/{a}"),
                _ => f.fecha.clone(),
            };
            w.write_record([
                fecha.as_str(),
                f.concepto.as_str(),
                f.categoria.as_deref().unwrap_or(NOMBRE_SIN_CLASIFICAR),
                &formatear_excel(f.importe_cent),
                &f.saldo_cent.map(formatear_excel).unwrap_or_default(),
                if f.origen == "manual" {
                    "Manual"
                } else {
                    "Automática"
                },
                f.nota.as_deref().unwrap_or(""),
            ])?;
        }
        w.flush()?;
    }
    Ok(salida)
}
