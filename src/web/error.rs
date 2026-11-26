//! Errores de la API: siempre JSON `{"error": "mensaje en español"}`.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug)]
pub struct ApiError {
    pub estado: StatusCode,
    pub mensaje: String,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn peticion(mensaje: impl Into<String>) -> Self {
        Self {
            estado: StatusCode::BAD_REQUEST,
            mensaje: mensaje.into(),
        }
    }

    pub fn no_encontrado(mensaje: impl Into<String>) -> Self {
        Self {
            estado: StatusCode::NOT_FOUND,
            mensaje: mensaje.into(),
        }
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        // Errores de validación conocidos: se devuelven tal cual con 400.
        if let Some(v) = e.downcast_ref::<Validacion>() {
            return Self::peticion(v.0.clone());
        }
        tracing::error!("error interno: {e:#}");
        Self {
            estado: StatusCode::INTERNAL_SERVER_ERROR,
            mensaje: format!("Error interno: {e:#}"),
        }
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        anyhow::Error::from(e).into()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.estado,
            Json(serde_json::json!({ "error": self.mensaje })),
        )
            .into_response()
    }
}

/// Error de datos introducidos por el usuario (se muestra tal cual, con código 400).
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Validacion(pub String);

/// Atajo para devolver un error de validación desde código que usa `anyhow`.
pub fn validacion(mensaje: impl Into<String>) -> anyhow::Error {
    Validacion(mensaje.into()).into()
}
