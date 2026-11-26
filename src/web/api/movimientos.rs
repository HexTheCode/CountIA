//! Tabla de movimientos y reclasificación manual.

use crate::movimientos::{self, Consulta, Fila, Pagina};
use crate::reglas;
use crate::web::Estado;
use crate::web::error::{ApiError, ApiResult, validacion};
use axum::Json;
use axum::extract::{Path, Query, State};
use serde::Deserialize;
use serde_json::Value;

pub async fn listar(
    State(st): State<Estado>,
    Query(c): Query<Consulta>,
) -> ApiResult<Json<Pagina>> {
    Ok(Json(
        st.db.con(move |conn| movimientos::listar(conn, &c)).await?,
    ))
}

#[derive(Deserialize)]
pub struct Cambio {
    /// `"auto"` (volver a reglas), `"sin"` (Sin clasificar a mano) o el id de la categoría.
    categoria: Option<Value>,
    nota: Option<String>,
}

pub async fn modificar(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Json(c): Json<Cambio>,
) -> ApiResult<Json<Fila>> {
    let fila = st
        .db
        .con(move |conn| {
            if movimientos::obtener(conn, id)?.is_none() {
                return Ok(None);
            }
            match c.categoria {
                None => {}
                Some(Value::String(s)) if s == "auto" => {
                    reglas::volver_a_automatico(conn, id)?;
                }
                Some(Value::String(s)) if s == "sin" => {
                    reglas::clasificar_a_mano(conn, id, None)?;
                }
                Some(v) => {
                    let cat = v
                        .as_i64()
                        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                        .ok_or_else(|| validacion("Categoría no válida"))?;
                    let existe: bool = conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM categorias WHERE id = ?1)",
                        [cat],
                        |r| r.get(0),
                    )?;
                    if !existe {
                        return Err(validacion("La categoría no existe"));
                    }
                    reglas::clasificar_a_mano(conn, id, Some(cat))?;
                }
            }
            if let Some(n) = &c.nota {
                movimientos::poner_nota(conn, id, n)?;
            }
            movimientos::obtener(conn, id)
        })
        .await?;
    fila.map(Json)
        .ok_or_else(|| ApiError::no_encontrado("El movimiento no existe"))
}
