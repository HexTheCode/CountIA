//! Endpoints JSON bajo `/api`.

pub mod actualizacion;
pub mod ajustes;
pub mod catalogo;
pub mod facturas;
pub mod importar;
pub mod movimientos;
pub mod resumen;

use super::Estado;
use axum::routing::{get, patch, post, put};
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
        .route(
            "/emisor",
            get(facturas::obtener_emisor).put(facturas::guardar_emisor),
        )
        .route("/facturas", get(facturas::listar).post(facturas::crear))
        .route(
            "/facturas/siguiente-numero",
            get(facturas::siguiente_numero),
        )
        .route("/facturas/calcular", post(facturas::calcular))
        .route(
            "/facturas/{id}",
            get(facturas::obtener)
                .put(facturas::actualizar)
                .delete(facturas::borrar),
        )
        .route("/facturas/{id}/html", get(facturas::html))
        .route(
            "/plantillas",
            get(facturas::listar_plantillas).post(facturas::crear_plantilla),
        )
        .route("/plantillas/marcadores", get(facturas::marcadores))
        .route("/plantillas/vista-previa", post(facturas::vista_previa))
        .route("/plantillas/convertir", post(facturas::convertir))
        .route(
            "/plantillas/{id}",
            get(facturas::obtener_plantilla)
                .put(facturas::actualizar_plantilla)
                .delete(facturas::borrar_plantilla),
        )
}

async fn salud() -> Json<Value> {
    Json(json!({ "app": crate::NOMBRE_APP, "version": crate::VERSION }))
}
