//! Tests de integración de la API (sin abrir puertos: se usa el router directamente).

mod comun;

use axum::http::{Method, StatusCode};
use comun::Cliente;

#[tokio::test]
async fn salud_y_estaticos() {
    let c = Cliente::nuevo();
    let (st, v) = c.get_json("/api/salud").await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["app"], "CountIA");

    let (st, cuerpo) = c.raw(Method::GET, "/", "127.0.0.1:8787", false).await;
    assert_eq!(st, StatusCode::OK);
    assert!(String::from_utf8_lossy(&cuerpo).contains("<title>CountIA</title>"));
}

#[tokio::test]
async fn seguridad_host_y_csrf() {
    let c = Cliente::nuevo();
    let (st, _) = c
        .raw(Method::GET, "/api/salud", "evil.com:8787", false)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = c
        .raw(Method::POST, "/api/salud", "127.0.0.1:8787", false)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}
