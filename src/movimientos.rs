//! Consulta de movimientos con filtros, ordenación y paginación.

use crate::importar::dinero::{Decimal, parsear_importe};
use crate::texto::normalizar;
use crate::web::error::validacion;
use anyhow::Result;
use chrono::NaiveDate;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};

pub const TAM_PAGINA_MAX: u32 = 500;

/// Filtros comunes a la tabla, la exportación y el resumen.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Filtro {
    /// `AAAA-MM-DD`, inclusive.
    pub desde: Option<String>,
    pub hasta: Option<String>,
    /// Id de categoría, o `sin` para "Sin clasificar".
    pub categoria: Option<String>,
    /// Texto libre (concepto) o importe exacto (`28,87`).
    pub q: Option<String>,
    /// `ingreso` o `gasto`.
    pub tipo: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Consulta {
    #[serde(flatten)]
    pub filtro: Filtro,
    pub orden: Option<String>,
    pub dir: Option<String>,
    pub pagina: Option<u32>,
    pub tam: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fila {
    pub id: i64,
    pub fecha: String,
    pub concepto: String,
    pub importe_cent: i64,
    pub saldo_cent: Option<i64>,
    pub categoria_id: Option<i64>,
    pub categoria: Option<String>,
    pub color: Option<String>,
    pub origen: String,
    pub nota: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pagina {
    pub filas: Vec<Fila>,
    pub total: i64,
    pub pagina: u32,
    pub tam: u32,
    pub paginas: u32,
    pub ingresos_cent: i64,
    pub gastos_cent: i64,
    pub neto_cent: i64,
}

fn no_vacio(o: &Option<String>) -> Option<&str> {
    o.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn fecha_valida(s: &str, campo: &str) -> Result<String> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(|d| d.to_string())
        .map_err(|_| validacion(format!("Fecha «{campo}» no válida: {s}")))
}

impl Filtro {
    /// Devuelve la cláusula `WHERE` (sobre `movimientos m`) y sus parámetros.
    pub fn sql(&self) -> Result<(String, Vec<Value>)> {
        let mut cond: Vec<String> = Vec::new();
        let mut p: Vec<Value> = Vec::new();

        if let Some(d) = no_vacio(&self.desde) {
            p.push(Value::Text(fecha_valida(d, "desde")?));
            cond.push(format!("m.fecha >= ?{}", p.len()));
        }
        if let Some(h) = no_vacio(&self.hasta) {
            p.push(Value::Text(fecha_valida(h, "hasta")?));
            cond.push(format!("m.fecha <= ?{}", p.len()));
        }
        match no_vacio(&self.categoria) {
            None => {}
            Some("sin") => cond.push("m.categoria_id IS NULL".into()),
            Some(id) => {
                let id: i64 = id
                    .parse()
                    .map_err(|_| validacion(format!("Categoría no válida: {id}")))?;
                p.push(Value::Integer(id));
                cond.push(format!("m.categoria_id = ?{}", p.len()));
            }
        }
        match no_vacio(&self.tipo) {
            None => {}
            Some("ingreso") => cond.push("m.importe_cent > 0".into()),
            Some("gasto") => cond.push("m.importe_cent < 0".into()),
            Some(otro) => return Err(validacion(format!("Tipo no válido: {otro}"))),
        }
        if let Some(q) = no_vacio(&self.q) {
            let patron = normalizar(q)
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            p.push(Value::Text(format!("%{patron}%")));
            let mut c = format!("m.concepto_norm LIKE ?{} ESCAPE '\\'", p.len());
            // Si el texto es un importe, también se buscan movimientos con ese importe.
            if let Ok(cent) = parsear_importe(q, Decimal::Auto) {
                p.push(Value::Integer(cent.abs()));
                c = format!("({c} OR ABS(m.importe_cent) = ?{})", p.len());
            }
            cond.push(c);
        }
        let w = if cond.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", cond.join(" AND "))
        };
        Ok((w, p))
    }
}

const SELECT_FILA: &str = "
    SELECT m.id, m.fecha, m.concepto, m.importe_cent, m.saldo_cent, m.categoria_id,
           c.nombre, c.color, m.origen_categoria, m.nota
    FROM movimientos m LEFT JOIN categorias c ON c.id = m.categoria_id";

fn leer_fila(r: &rusqlite::Row<'_>) -> rusqlite::Result<Fila> {
    Ok(Fila {
        id: r.get(0)?,
        fecha: r.get(1)?,
        concepto: r.get(2)?,
        importe_cent: r.get(3)?,
        saldo_cent: r.get(4)?,
        categoria_id: r.get(5)?,
        categoria: r.get(6)?,
        color: r.get(7)?,
        origen: r.get(8)?,
        nota: r.get(9)?,
    })
}

fn orden_sql(orden: Option<&str>, dir: Option<&str>) -> String {
    let d = if dir == Some("asc") { "ASC" } else { "DESC" };
    let col = match orden {
        Some("importe") => "m.importe_cent",
        Some("concepto") => "m.concepto_norm",
        Some("categoria") => "COALESCE(c.nombre, '')",
        Some("saldo") => "m.saldo_cent",
        _ => "m.fecha",
    };
    format!("ORDER BY {col} {d}, m.fecha {d}, m.id {d}")
}

pub fn listar(conn: &Connection, c: &Consulta) -> Result<Pagina> {
    let (w, p) = c.filtro.sql()?;
    let (total, ingresos, gastos): (i64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN m.importe_cent > 0 THEN m.importe_cent END), 0),
                    COALESCE(SUM(CASE WHEN m.importe_cent < 0 THEN m.importe_cent END), 0)
             FROM movimientos m {w}"
        ),
        params_from_iter(p.iter()),
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let tam = c.tam.unwrap_or(50).clamp(1, TAM_PAGINA_MAX);
    let paginas = ((total as u64).div_ceil(tam as u64)).max(1) as u32;
    let pagina = c.pagina.unwrap_or(1).clamp(1, paginas);
    let offset = (pagina - 1) as i64 * tam as i64;
    let sql = format!(
        "{SELECT_FILA} {w} {} LIMIT {tam} OFFSET {offset}",
        orden_sql(c.orden.as_deref(), c.dir.as_deref())
    );
    let mut st = conn.prepare(&sql)?;
    let filas = st
        .query_map(params_from_iter(p.iter()), leer_fila)?
        .collect::<Result<_, _>>()?;
    Ok(Pagina {
        filas,
        total,
        pagina,
        tam,
        paginas,
        ingresos_cent: ingresos,
        gastos_cent: gastos,
        neto_cent: ingresos + gastos,
    })
}

/// Todos los movimientos del filtro (para exportar), ordenados por fecha ascendente.
pub fn todos(conn: &Connection, f: &Filtro) -> Result<Vec<Fila>> {
    let (w, p) = f.sql()?;
    let mut st = conn.prepare(&format!("{SELECT_FILA} {w} ORDER BY m.fecha, m.id"))?;
    let v = st
        .query_map(params_from_iter(p.iter()), leer_fila)?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn obtener(conn: &Connection, id: i64) -> Result<Option<Fila>> {
    Ok(conn
        .query_row(&format!("{SELECT_FILA} WHERE m.id = ?1"), [id], leer_fila)
        .optional()?)
}

pub fn poner_nota(conn: &Connection, id: i64, nota: &str) -> Result<bool> {
    let nota = nota.trim();
    let valor = (!nota.is_empty()).then_some(nota);
    Ok(conn.execute(
        "UPDATE movimientos SET nota = ?1 WHERE id = ?2",
        rusqlite::params![valor, id],
    )? > 0)
}
