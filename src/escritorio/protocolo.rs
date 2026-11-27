//! Puente entre el protocolo propio de la ventana (`countia://`) y el router de axum.
//!
//! La ventana carga [`URL_INICIO`] y todas sus peticiones (la página, `app.js`, `/api/…`) llegan
//! aquí en memoria, sin abrir ningún puerto: se pasan al [`web::router_interno`] y su respuesta se
//! devuelve entera. Usa los tipos del crate `http`, que son los mismos que los de Tauri
//! (`tauri::http`), así que se prueba sin ventana (ver `tests/api.rs`).
//!
//! [`web::router_interno`]: crate::web::router_interno

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, StatusCode, header};
use http_body_util::BodyExt;
use tower::ServiceExt;

/// Nombre del protocolo propio.
pub const ESQUEMA: &str = "countia";

/// Dirección con la que se abre la ventana. WebView2 (Windows) no admite protocolos propios
/// tal cual: Tauri los sirve como `http://<esquema>.localhost/`.
pub const URL_INICIO: &str = if cfg!(windows) {
    "http://countia.localhost/"
} else {
    "countia://localhost/"
};

/// Atiende una petición de la ventana con `router` y devuelve la respuesta completa.
pub async fn atender(router: Router, peticion: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let (partes, cuerpo) = peticion.into_parts();
    let metodo = partes.method.clone();
    let ruta = partes.uri.path().to_owned();
    // El router de axum no falla nunca (`Infallible`): los errores ya vienen como respuestas.
    let Ok(respuesta) = router
        .oneshot(Request::from_parts(partes, Body::from(cuerpo)))
        .await;
    let (partes, cuerpo) = respuesta.into_parts();
    tracing::debug!("ventana: {metodo} {ruta} → {}", partes.status.as_u16());
    match cuerpo.collect().await {
        Ok(c) => Response::from_parts(partes, c.to_bytes().to_vec()),
        Err(e) => {
            tracing::error!("{metodo} {ruta}: no se pudo leer la respuesta: {e}");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error interno de CountIA. Vuelve a intentarlo.",
            )
        }
    }
}

/// Respuesta para las peticiones que llegan antes de que CountIA esté listo.
pub fn no_disponible() -> Response<Vec<u8>> {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "CountIA todavía se está abriendo. Vuelve a intentarlo en unos segundos.",
    )
}

fn error(estado: StatusCode, mensaje: &str) -> Response<Vec<u8>> {
    let cuerpo = serde_json::json!({ "error": mensaje });
    let mut r = Response::new(cuerpo.to_string().into_bytes());
    *r.status_mut() = estado;
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json"),
    );
    r
}
