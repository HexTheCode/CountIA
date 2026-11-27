//! Utilidades compartidas por los tests de integración.
#![allow(dead_code)]

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, Response, StatusCode, header};
use countia::config::Config;
use countia::db::Db;
use countia::escritorio::protocolo;
use countia::paths::Rutas;
use countia::web::{Estado, router, router_interno};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub const HOST: &str = "127.0.0.1:8787";

/// Por dónde llegan las peticiones a la API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camino {
    /// Servidor HTTP (modo navegador): `web::router`, con el filtro de `Host` y `X-CountIA`.
    Http,
    /// Ventana de escritorio: `escritorio::protocolo::atender` con `web::router_interno`.
    Ventana,
}

pub struct Cliente {
    pub router: Router,
    pub estado: Estado,
    pub camino: Camino,
    _dir: tempfile::TempDir,
}

impl Cliente {
    /// Cliente por HTTP.
    pub fn nuevo() -> Self {
        Self::por(Camino::Http)
    }

    pub fn por(camino: Camino) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let rutas = Rutas::en(dir.path());
        rutas.crear_carpetas().unwrap();
        let db = Db::abrir(&rutas.bd).unwrap();
        let (estado, router) = match camino {
            Camino::Http => {
                let e = Estado::nuevo(db, rutas, Config::default(), 8787);
                (e.clone(), router(e))
            }
            Camino::Ventana => {
                let e = Estado::ventana(db, rutas, Config::default());
                (e.clone(), router_interno(e))
            }
        };
        Self {
            router,
            estado,
            camino,
            _dir: dir,
        }
    }

    pub async fn enviar(&self, req: Request<Body>) -> (StatusCode, Vec<u8>) {
        let resp = self.enviar_completa(req).await;
        (resp.status(), resp.into_body())
    }

    /// Como [`Cliente::enviar`], pero con las cabeceras de la respuesta.
    pub async fn enviar_completa(&self, req: Request<Body>) -> Response<Vec<u8>> {
        match self.camino {
            Camino::Http => {
                let resp = self.router.clone().oneshot(req).await.unwrap();
                let (partes, cuerpo) = resp.into_parts();
                let cuerpo = cuerpo.collect().await.unwrap().to_bytes();
                Response::from_parts(partes, cuerpo.to_vec())
            }
            Camino::Ventana => {
                let (mut partes, cuerpo) = req.into_parts();
                // Como la ventana: dirección completa del protocolo propio y sin cabecera `Host`.
                if partes.uri.scheme().is_none() {
                    let ruta = partes.uri.path_and_query().map_or("/", |p| p.as_str());
                    let base = protocolo::URL_INICIO.trim_end_matches('/');
                    partes.uri = format!("{base}{ruta}").parse().unwrap();
                }
                partes.headers.remove(header::HOST);
                let cuerpo = cuerpo.collect().await.unwrap().to_bytes().to_vec();
                protocolo::atender(self.router.clone(), Request::from_parts(partes, cuerpo)).await
            }
        }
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
