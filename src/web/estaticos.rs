//! Ficheros de `web/` embebidos en el binario.

use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "web/"]
struct Web;

/// Icono de la aplicación (el mismo que se embebe en el `.exe`).
pub const ICONO_ICO: &[u8] = include_bytes!("../../assets/countia.ico");

pub async fn servir(uri: Uri) -> Response {
    let ruta = uri.path().trim_start_matches('/');
    if ruta == "favicon.ico" {
        return ([(header::CONTENT_TYPE, "image/x-icon")], ICONO_ICO).into_response();
    }
    let ruta = if ruta.is_empty() { "index.html" } else { ruta };
    match Web::get(ruta) {
        Some(f) => {
            let mime = mime_guess::from_path(ruta).first_or_octet_stream();
            (
                [
                    (header::CONTENT_TYPE, mime.as_ref().to_string()),
                    (header::CACHE_CONTROL, "no-cache".to_string()),
                ],
                f.data,
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "No encontrado").into_response(),
    }
}
