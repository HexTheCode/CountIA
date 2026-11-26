//! Utilidades compartidas por los tests de integración.
#![allow(dead_code)]

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use countia::config::Config;
use countia::db::Db;
use countia::paths::Rutas;
use countia::web::{Estado, router};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub const HOST: &str = "127.0.0.1:8787";

pub struct Cliente {
    pub router: Router,
    pub estado: Estado,
    _dir: tempfile::TempDir,
}

impl Cliente {
    pub fn nuevo() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let rutas = Rutas::en(dir.path());
        rutas.crear_carpetas().unwrap();
        let db = Db::abrir(&rutas.bd).unwrap();
        let estado = Estado::nuevo(db, rutas, Config::default(), 8787);
        Self {
            router: router(estado.clone()),
            estado,
            _dir: dir,
        }
    }

    pub async fn enviar(&self, req: Request<Body>) -> (StatusCode, Vec<u8>) {
        let resp = self.router.clone().oneshot(req).await.unwrap();
        let st = resp.status();
        let cuerpo = resp.into_body().collect().await.unwrap().to_bytes();
        (st, cuerpo.to_vec())
    }

    pub async fn raw(
        &self,
        metodo: Method,
        uri: &str,
        host: &str,
        csrf: bool,
    ) -> (StatusCode, Vec<u8>) {
        let mut b = Request::builder()
            .method(metodo)
            .uri(uri)
            .header(header::HOST, host);
        if csrf {
            b = b.header("x-countia", "1");
        }
        self.enviar(b.body(Body::empty()).unwrap()).await
    }

    pub async fn get_json(&self, uri: &str) -> (StatusCode, Value) {
        let (st, cuerpo) = self.raw(Method::GET, uri, HOST, false).await;
        (st, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
    }

    pub async fn json(&self, metodo: Method, uri: &str, cuerpo: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(metodo)
            .uri(uri)
            .header(header::HOST, HOST)
            .header("x-countia", "1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(cuerpo.to_string()))
            .unwrap();
        let (st, cuerpo) = self.enviar(req).await;
        (st, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
    }

    /// Sube un fichero como `multipart/form-data` en el campo `fichero`.
    pub async fn subir(&self, uri: &str, nombre: &str, datos: &[u8]) -> (StatusCode, Value) {
        let limite = "----countia-test";
        let mut cuerpo = Vec::new();
        cuerpo.extend_from_slice(
            format!(
                "--{limite}\r\nContent-Disposition: form-data; name=\"fichero\"; \
                 filename=\"{nombre}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        cuerpo.extend_from_slice(datos);
        cuerpo.extend_from_slice(format!("\r\n--{limite}--\r\n").as_bytes());
        let req = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::HOST, HOST)
            .header("x-countia", "1")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={limite}"),
            )
            .body(Body::from(cuerpo))
            .unwrap();
        let (st, cuerpo) = self.enviar(req).await;
        (st, serde_json::from_slice(&cuerpo).unwrap_or(Value::Null))
    }
}
