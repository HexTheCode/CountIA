//! Categorías y reglas.

use crate::categorias::{self, Categoria, DatosCategoria};
use crate::reglas::{self, Motor, Regla};
use crate::texto::normalizar;
use crate::web::Estado;
use crate::web::error::{ApiError, ApiResult};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

fn encontrado(ok: bool, que: &str) -> ApiResult<StatusCode> {
    if ok {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::no_encontrado(format!("{que} no existe")))
    }
}

pub async fn listar_categorias(State(st): State<Estado>) -> ApiResult<Json<Vec<Categoria>>> {
    Ok(Json(st.db.con(|c| categorias::listar(c)).await?))
}

pub async fn crear_categoria(
    State(st): State<Estado>,
    Json(d): Json<DatosCategoria>,
) -> ApiResult<Json<Value>> {
    let id = st.db.con(move |c| categorias::crear(c, &d)).await?;
    Ok(Json(json!({ "id": id })))
}

pub async fn actualizar_categoria(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Json(d): Json<DatosCategoria>,
) -> ApiResult<StatusCode> {
    let ok = st
        .db
        .con(move |c| categorias::actualizar(c, id, &d))
        .await?;
    encontrado(ok, "La categoría")
}

pub async fn borrar_categoria(
    State(st): State<Estado>,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let ok = st.db.con(move |c| categorias::borrar(c, id)).await?;
    encontrado(ok, "La categoría")
}

pub async fn listar_reglas(State(st): State<Estado>) -> ApiResult<Json<Vec<Regla>>> {
    Ok(Json(st.db.con(|c| reglas::listar(c)).await?))
}

pub async fn crear_regla(State(st): State<Estado>, Json(r): Json<Regla>) -> ApiResult<Json<Value>> {
    let id = st.db.con(move |c| reglas::crear(c, &r)).await?;
    Ok(Json(json!({ "id": id })))
}

pub async fn actualizar_regla(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Json(r): Json<Regla>,
) -> ApiResult<StatusCode> {
    let ok = st.db.con(move |c| reglas::actualizar(c, id, &r)).await?;
    encontrado(ok, "La regla")
}

pub async fn borrar_regla(State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let ok = st.db.con(move |c| reglas::borrar(c, id)).await?;
    encontrado(ok, "La regla")
}

pub async fn reaplicar(State(st): State<Estado>) -> ApiResult<Json<Value>> {
    let n = st.db.con(reglas::reaplicar).await?;
    Ok(Json(json!({ "cambiados": n })))
}

#[derive(Deserialize)]
pub struct Prueba {
    concepto: String,
    #[serde(default)]
    importe_cent: i64,
}

/// Indica qué categoría recibiría un concepto con las reglas actuales.
pub async fn probar(State(st): State<Estado>, Json(p): Json<Prueba>) -> ApiResult<Json<Value>> {
    let r = st
        .db
        .con(move |conn| {
            let res = Motor::cargar(conn)?.clasificar(&normalizar(&p.concepto), p.importe_cent);
            let nombre: Option<String> = match res {
                Some((cat, _)) => conn
                    .query_row("SELECT nombre FROM categorias WHERE id = ?1", [cat], |r| {
                        r.get(0)
                    })
                    .ok(),
                None => None,
            };
            Ok(json!({
                "categoria_id": res.map(|x| x.0),
                "regla_id": res.map(|x| x.1),
                "categoria": nombre,
            }))
        })
        .await?;
    Ok(Json(r))
}
