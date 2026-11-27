//! Protecciones para un servidor local.
//!
//! Aunque solo escuchamos en `127.0.0.1`, cualquier web abierta en el navegador puede lanzar
//! peticiones contra él:
//! - **DNS rebinding**: se exige que la cabecera `Host` sea `127.0.0.1:<puerto>` o
//!   `localhost:<puerto>`.
//! - **CSRF**: las peticiones que modifican datos deben llevar la cabecera `X-CountIA`, que una
//!   web externa no puede añadir sin pasar un preflight CORS (que no concedemos).
//!
//! La ventana de escritorio no usa la red (protocolo propio, ver `escritorio::protocolo`), así que
//! su router solo lleva las [`cabeceras`] de seguridad, no el [`filtro`].

use super::Estado;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub const CABECERA_CSRF: &str = "x-countia";

/// Rechaza las peticiones con un `Host` ajeno o sin la cabecera `X-CountIA` (solo para HTTP).
pub async fn filtro(State(estado): State<Estado>, req: Request, next: Next) -> Response {
    // En HTTP/2 (HTTPS) no hay cabecera Host: el destino viaja en `:authority` (la URI).
    let host_ok = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .or_else(|| req.uri().authority().map(|a| a.as_str()))
        .is_some_and(|h| host_permitido(h, estado.puerto));
    if !host_ok {
        return (StatusCode::FORBIDDEN, "Host no permitido").into_response();
    }
    let lectura = matches!(*req.method(), Method::GET | Method::HEAD);
    if !lectura && !req.headers().contains_key(CABECERA_CSRF) {
        return (StatusCode::FORBIDDEN, "Falta la cabecera X-CountIA").into_response();
    }
    next.run(req).await
}

/// Cabeceras de seguridad en todas las respuestas (HTTP y ventana de escritorio).
pub async fn cabeceras(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
             img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'",
        ),
    );
    resp
}

pub fn host_permitido(host: &str, puerto: u16) -> bool {
    let host = host.to_ascii_lowercase();
    let (nombre, p) = match host.rsplit_once(':') {
        Some((n, p)) => (n, p.parse::<u16>().ok()),
        None => (host.as_str(), None),
    };
    matches!(nombre, "127.0.0.1" | "localhost") && p == Some(puerto)
}

#[cfg(test)]
mod tests {
    use super::host_permitido;

    #[test]
    fn hosts() {
        assert!(host_permitido("127.0.0.1:8787", 8787));
        assert!(host_permitido("LOCALHOST:8787", 8787));
        assert!(!host_permitido("127.0.0.1:9000", 8787));
        assert!(!host_permitido("evil.com:8787", 8787));
        assert!(!host_permitido("127.0.0.1", 8787));
        assert!(!host_permitido("127.0.0.1.evil.com:8787", 8787));
    }
}
