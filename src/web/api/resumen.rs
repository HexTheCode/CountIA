//! Resumen y exportación CSV.

use crate::movimientos::{self, Filtro};
use crate::resumen::{self, Resumen};
use crate::web::Estado;
use crate::web::error::ApiResult;
use axum::Json;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};

pub async fn resumen(
    State(st): State<Estado>,
    Query(f): Query<Filtro>,
) -> ApiResult<Json<Resumen>> {
    Ok(Json(st.db.con(move |c| resumen::calcular(c, &f)).await?))
}

pub async fn exportar_csv(
    State(st): State<Estado>,
    Query(f): Query<Filtro>,
) -> ApiResult<Response> {
    let datos = st
        .db
        .con(move |c| resumen::exportar_csv(&movimientos::todos(c, &f)?))
        .await?;
    let nombre = format!(
        "countia-movimientos-{}.csv",
        chrono::Local::now().format("%Y-%m-%d")
    );
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nombre}\""),
            ),
        ],
        datos,
    )
        .into_response())
}
