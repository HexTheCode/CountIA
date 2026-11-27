//! Endpoints JSON bajo `/api`.

pub mod actualizacion;
pub mod ajustes;
pub mod catalogo;
pub mod importar;
pub mod movimientos;
pub mod resumen;

use super::Estado;
use axum::extract::State;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde_json::{Value, json};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/salud", get(salud))
        .route("/actualizacion", get(actualizacion::obtener))
        .route("/actualizacion/comprobar", post(actualizacion::comprobar))
        .route("/actualizacion/instalar", post(actualizacion::instalar))
        .route("/importar/previsualizar", post(importar::previsualizar))
        .route("/importar/confirmar", post(importar::confirmar))
        .route("/importar/pendiente/{token}", delete(importar::descartar))
        .route("/importaciones", get(importar::historial))
        .route("/importaciones/{id}/errores", get(importar::errores))
        .route("/movimientos", get(movimientos::listar))
        .route("/movimientos/exportar.csv", get(resumen::exportar_csv))
        .route("/movimientos/{id}", patch(movimientos::modificar))
        .route("/resumen", get(resumen::resumen))
        .route(
            "/categorias",
            get(catalogo::listar_categorias).post(catalogo::crear_categoria),
        )
        .route(
            "/categorias/{id}",
            put(catalogo::actualizar_categoria).delete(catalogo::borrar_categoria),
        )
        .route(
            "/reglas",
            get(catalogo::listar_reglas).post(catalogo::crear_regla),
        )
        .route(
            "/reglas/{id}",
            put(catalogo::actualizar_regla).delete(catalogo::borrar_regla),
        )
        .route("/reglas/reaplicar", post(catalogo::reaplicar))
        .route("/reglas/probar", post(catalogo::probar))
        .route("/ajustes", get(ajustes::obtener).put(ajustes::guardar))
        .route("/copias", get(ajustes::listar_copias))
        .route("/copias/exportar", get(ajustes::exportar_copia))
        .route(
            "/perfiles",
            get(ajustes::listar_perfiles).post(ajustes::crear_perfil),
        )
        .route(
            "/perfiles/{id}",
            put(ajustes::actualizar_perfil).delete(ajustes::borrar_perfil),
        )
}

async fn salud(State(st): State<Estado>) -> Json<Value> {
    Json(json!({ "app": crate::NOMBRE_APP, "version": crate::VERSION, "modo": st.modo }))
}
