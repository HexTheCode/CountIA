//! Endpoints JSON bajo `/api`.

use super::Estado;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

pub fn rutas() -> Router<Estado> {
    Router::new().route("/salud", get(salud))
}

async fn salud() -> Json<Value> {
    Json(json!({ "app": crate::NOMBRE_APP, "version": crate::VERSION }))
}
