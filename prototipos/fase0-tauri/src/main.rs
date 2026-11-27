//! Prueba de concepto: ventana Tauri 2 con el protocolo `countia` servido por un router axum en
//! memoria (sin TCP). La página se prueba sola, guarda `resultado-spike.txt` junto al .exe y, salvo
//! con `--salir`, se cierra al terminar.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use axum::body::Body;
use axum::extract::{Multipart, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::PathBuf;
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};
use tower::ServiceExt;

const INDEX: &str = include_str!("index.html");
const PRUEBA: &str = include_str!("prueba.js");

fn salida() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("resultado-spike.txt")))
        .unwrap_or_else(|| "resultado-spike.txt".into())
}

fn anotar(texto: &str) {
    eprintln!("{texto}");
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(salida())
        .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{texto}\n").as_bytes()));
}

fn router(app: AppHandle) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], INDEX) }),
        )
        .route(
            "/prueba.js",
            get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], PRUEBA) }),
        )
        .route(
            "/api/salud",
            get(|| async { Json(json!({"app": "CountIA", "modo": "ventana"})) }),
        )
        .route(
            "/api/eco",
            post(|Json(v): Json<Value>| async move { Json(v) }),
        )
        .route(
            "/api/fallo",
            get(|| async {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": "Fecha no válida"})),
                )
            }),
        )
        .route(
            "/api/csv",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                        (
                            header::CONTENT_DISPOSITION,
                            "attachment; filename=\"movimientos.csv\"",
                        ),
                    ],
                    "\u{feff}fecha;concepto;importe\r\n2026-11-03;Cañón;-12,00\r\n",
                )
            }),
        )
        .route("/api/subir", post(subir))
        .route("/api/subir-crudo", post(subir_crudo))
        .route("/api/resultado", post(resultado))
        .route(
            "/api/paso",
            post(|Json(r): Json<Value>| async move {
                anotar(&format!(
                    "paso  {} · {} · {}",
                    if r["ok"].as_bool() == Some(true) {
                        "OK   "
                    } else {
                        "FALLO"
                    },
                    r["nombre"].as_str().unwrap_or(""),
                    r["detalle"].as_str().unwrap_or("")
                ));
                StatusCode::NO_CONTENT
            }),
        )
        .layer(axum::extract::DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(axum::middleware::map_response(
            |mut r: Response| async move {
                // La misma CSP que CountIA (src/web/seguridad.rs).
                r.headers_mut().insert(
                    header::CONTENT_SECURITY_POLICY,
                    axum::http::HeaderValue::from_static(
                        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
                 img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'",
                    ),
                );
                r
            },
        ))
        .with_state(app)
}

async fn subir(mut m: Multipart) -> Result<Json<Value>, (StatusCode, String)> {
    let mal =
        |e: axum::extract::multipart::MultipartError| (StatusCode::BAD_REQUEST, e.to_string());
    let campo = m
        .next_field()
        .await
        .map_err(mal)?
        .ok_or((StatusCode::BAD_REQUEST, "vacío".into()))?;
    let nombre = campo.file_name().unwrap_or_default().to_string();
    let datos = campo.bytes().await.map_err(mal)?;
    let suma = datos
        .iter()
        .fold(0u64, |s, b| (s + *b as u64) % 1_000_000_007);
    Ok(Json(
        json!({"nombre": nombre, "bytes": datos.len(), "suma": suma}),
    ))
}

async fn subir_crudo(cab: axum::http::HeaderMap, cuerpo: axum::body::Bytes) -> Json<Value> {
    let nombre = cab
        .get("x-nombre")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let nombre = percent_decode(nombre);
    let suma = cuerpo
        .iter()
        .fold(0u64, |s, b| (s + *b as u64) % 1_000_000_007);
    Json(json!({"nombre": nombre, "bytes": cuerpo.len(), "suma": suma}))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && i + 2 <= b.len() - 1 {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn resultado(State(app): State<AppHandle>, Json(v): Json<Value>) -> impl IntoResponse {
    anotar(&format!("navegador: {}", v["ua"]));
    let mut fallos = 0;
    for r in v["resultados"].as_array().into_iter().flatten() {
        let ok = r["ok"].as_bool() == Some(true);
        fallos += usize::from(!ok);
        anotar(&format!(
            "{} · {} · {}",
            if ok { "OK   " } else { "FALLO" },
            r["nombre"].as_str().unwrap_or(""),
            r["detalle"].as_str().unwrap_or("")
        ));
    }
    anotar(&format!("FIN: {fallos} fallos"));
    if std::env::args().any(|a| a == "--salir") {
        let code = if fallos == 0 { 0 } else { 1 };
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            app.exit(code);
        });
    }
    StatusCode::NO_CONTENT
}

fn main() {
    let _ = std::fs::remove_file(salida());
    anotar(&format!(
        "spike CountIA · {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let handle = rt.handle().clone();

    let construido = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("countia", move |ctx, peticion, responder| {
            anotar(&format!(
                "petición {} {} ({} bytes)",
                peticion.method(),
                peticion.uri(),
                peticion.body().len()
            ));
            let router = router(ctx.app_handle().clone());
            handle.spawn(async move {
                let (partes, cuerpo) = peticion.into_parts();
                let peticion = axum::http::Request::from_parts(partes, Body::from(cuerpo));
                let resp: Response = router.oneshot(peticion).await.unwrap();
                let (partes, cuerpo) = resp.into_parts();
                let bytes = cuerpo
                    .collect()
                    .await
                    .map(|c| c.to_bytes().to_vec())
                    .unwrap_or_default();
                responder.respond(tauri::http::Response::from_parts(partes, bytes));
            });
        })
        .setup(|app| {
            let caso = std::env::args()
                .find_map(|a| a.strip_prefix("--caso=").map(str::to_string))
                .unwrap_or_else(|| "todos".into());
            let base = if cfg!(windows) {
                "http://countia.localhost/"
            } else {
                "countia://localhost/"
            };
            let url = format!("{base}?caso={caso}");
            let r = WebviewWindowBuilder::new(
                app,
                "principal",
                WebviewUrl::CustomProtocol(url.parse().unwrap()),
            )
            .title("Prueba CountIA")
            .inner_size(900.0, 700.0)
            .disable_drag_drop_handler()
            .build();
            match r {
                Ok(_) => anotar("ventana creada"),
                Err(e) => {
                    anotar(&format!("ERROR_VENTANA: {e}"));
                    std::process::exit(3);
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    match construido {
        Ok(app) => app.run(|_, _| {}),
        Err(e) => {
            anotar(&format!("ERROR_BUILDER: {e}"));
            std::process::exit(2);
        }
    }
}
