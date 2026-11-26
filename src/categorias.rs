//! Categorías de movimientos. "Sin clasificar" no es una fila: es `categoria_id = NULL`.

use crate::web::error::validacion;
use anyhow::Result;
use rusqlite::{Connection, ErrorCode, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct Categoria {
    pub id: i64,
    pub nombre: String,
    pub color: String,
    /// Movimientos asignados (informativo, para avisar antes de borrar).
    pub movimientos: i64,
    pub reglas: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatosCategoria {
    pub nombre: String,
    #[serde(default = "color_por_defecto")]
    pub color: String,
}

fn color_por_defecto() -> String {
    "#6b7280".into()
}

pub fn listar(conn: &Connection) -> Result<Vec<Categoria>> {
    let mut st = conn.prepare(
        "SELECT c.id, c.nombre, c.color,
                (SELECT COUNT(*) FROM movimientos m WHERE m.categoria_id = c.id),
                (SELECT COUNT(*) FROM reglas r WHERE r.categoria_id = c.id)
         FROM categorias c ORDER BY c.nombre COLLATE NOCASE",
    )?;
    let v = st
        .query_map([], |r| {
            Ok(Categoria {
                id: r.get(0)?,
                nombre: r.get(1)?,
                color: r.get(2)?,
                movimientos: r.get(3)?,
                reglas: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn validar(d: &DatosCategoria) -> Result<(String, String)> {
    let nombre = d.nombre.trim().to_string();
    if nombre.is_empty() {
        return Err(validacion("El nombre de la categoría no puede estar vacío"));
    }
    if nombre.chars().count() > 60 {
        return Err(validacion(
            "El nombre es demasiado largo (máximo 60 letras)",
        ));
    }
    if crate::texto::normalizar(&nombre) == "SIN CLASIFICAR" {
        return Err(validacion("«Sin clasificar» es un nombre reservado"));
    }
    let color = d.color.trim().to_lowercase();
    let valido = color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valido {
        return Err(validacion("Color no válido (formato #rrggbb)"));
    }
    Ok((nombre, color))
}

fn traducir_unico(e: rusqlite::Error) -> anyhow::Error {
    match e.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => {
            validacion("Ya existe una categoría con ese nombre")
        }
        _ => e.into(),
    }
}

pub fn crear(conn: &Connection, d: &DatosCategoria) -> Result<i64> {
    let (nombre, color) = validar(d)?;
    conn.execute(
        "INSERT INTO categorias (nombre, color) VALUES (?1, ?2)",
        params![nombre, color],
    )
    .map_err(traducir_unico)?;
    Ok(conn.last_insert_rowid())
}

pub fn actualizar(conn: &Connection, id: i64, d: &DatosCategoria) -> Result<bool> {
    let (nombre, color) = validar(d)?;
    let n = conn
        .execute(
            "UPDATE categorias SET nombre = ?1, color = ?2 WHERE id = ?3",
            params![nombre, color, id],
        )
        .map_err(traducir_unico)?;
    Ok(n > 0)
}

/// Borra la categoría y sus reglas. Sus movimientos pasan a "Sin clasificar"; los que estaban
/// clasificados automáticamente vuelven a ser candidatos para otras reglas al reaplicarlas.
pub fn borrar(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM categorias WHERE id = ?1", [id])? > 0)
}
