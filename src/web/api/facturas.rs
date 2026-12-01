//! Facturas, datos del emisor y plantillas de factura.

use crate::facturas::{self, DatosFactura, Emisor, Factura, ResumenFactura, plantillas};
use crate::generar_plantillas;
use crate::web::Estado;
use crate::web::error::{ApiError, ApiResult, validacion};
use axum::Json;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

fn encontrado(ok: bool, que: &str) -> ApiResult<StatusCode> {
    if ok {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::no_encontrado(format!("{que} no existe")))
    }
}

// --- Emisor ---------------------------------------------------------------------------------

pub async fn obtener_emisor(State(st): State<Estado>) -> ApiResult<Json<Emisor>> {
    Ok(Json(st.db.con(|c| facturas::emisor(c)).await?))
}

pub async fn guardar_emisor(
    State(st): State<Estado>,
    Json(e): Json<Emisor>,
) -> ApiResult<StatusCode> {
    st.db.con(move |c| facturas::guardar_emisor(c, &e)).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Facturas -------------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct FiltroFacturas {
    anio: Option<i64>,
}

pub async fn listar(
    State(st): State<Estado>,
    Query(f): Query<FiltroFacturas>,
) -> ApiResult<Json<Vec<ResumenFactura>>> {
    Ok(Json(st.db.con(move |c| facturas::listar(c, f.anio)).await?))
}

pub async fn obtener(State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<Json<Factura>> {
    st.db
        .con(move |c| facturas::obtener(c, id))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::no_encontrado("La factura no existe"))
}

pub async fn crear(
    State(st): State<Estado>,
    Json(d): Json<DatosFactura>,
) -> ApiResult<Json<Value>> {
    let (id, numero) = st
        .db
        .con(move |c| {
            let id = facturas::crear(c, &d)?;
            let numero = facturas::obtener(c, id)?.map(|f| f.numero);
            Ok((id, numero))
        })
        .await?;
    Ok(Json(json!({ "id": id, "numero": numero })))
}

pub async fn actualizar(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Json(d): Json<DatosFactura>,
) -> ApiResult<StatusCode> {
    let ok = st.db.con(move |c| facturas::actualizar(c, id, &d)).await?;
    encontrado(ok, "La factura")
}

pub async fn borrar(State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let ok = st.db.con(move |c| facturas::borrar(c, id)).await?;
    encontrado(ok, "La factura")
}

#[derive(Deserialize)]
pub struct ConsultaNumero {
    serie: Option<String>,
    fecha: String,
}

pub async fn siguiente_numero(
    State(st): State<Estado>,
    Query(q): Query<ConsultaNumero>,
) -> ApiResult<Json<Value>> {
    let numero = st
        .db
        .con(move |c| facturas::siguiente_numero(c, q.serie.as_deref(), &q.fecha))
        .await?;
    Ok(Json(json!({ "numero": numero })))
}

#[derive(Deserialize)]
pub struct Calculo {
    lineas: Vec<facturas::Linea>,
    #[serde(default)]
    irpf_pct: i64,
}

/// Totales de unas líneas sin guardar nada (para ir mostrándolos mientras se escribe).
pub async fn calcular(Json(c): Json<Calculo>) -> ApiResult<Json<facturas::Totales>> {
    if c.lineas.len() > facturas::MAX_LINEAS {
        return Err(validacion("Demasiadas líneas").into());
    }
    let lineas: Vec<_> = c
        .lineas
        .into_iter()
        .map(|mut l| {
            l.cantidad = l.cantidad.clamp(-100_000_000, 100_000_000);
            l.precio_cent = l.precio_cent.clamp(-100_000_000_000, 100_000_000_000);
            l.iva_pct = l.iva_pct.clamp(0, 100);
            l
        })
        .collect();
    Ok(Json(facturas::calcular(&lineas, c.irpf_pct.clamp(0, 100))))
}

#[derive(Deserialize)]
pub struct ConsultaHtml {
    plantilla: Option<i64>,
    /// `1`: abre el diálogo de imprimir del navegador al cargar.
    imprimir: Option<u8>,
}

/// Página de una factura lista para imprimir o guardar como PDF desde el navegador.
pub async fn html(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Query(q): Query<ConsultaHtml>,
) -> ApiResult<Response> {
    let mut html = st
        .db
        .con(move |c| facturas::html(c, id, q.plantilla))
        .await?
        .ok_or_else(|| ApiError::no_encontrado("La factura no existe"))?;
    if q.imprimir == Some(1) {
        let script = "<script src=\"/imprimir.js\"></script>";
        match html.rfind("</body>") {
            Some(i) => html.insert_str(i, script),
            None => html.push_str(script),
        }
    }
    Ok(pagina(html))
}

/// Respuesta HTML de una plantilla. Su propio JavaScript no se ejecuta (solo `/imprimir.js`).
fn pagina(html: String) -> Response {
    let mut r = ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

// --- Plantillas -----------------------------------------------------------------------------

pub async fn listar_plantillas(
    State(st): State<Estado>,
) -> ApiResult<Json<Vec<plantillas::ResumenPlantilla>>> {
    Ok(Json(st.db.con(|c| plantillas::listar(c)).await?))
}

pub async fn obtener_plantilla(
    State(st): State<Estado>,
    Path(id): Path<i64>,
) -> ApiResult<Json<plantillas::PlantillaGuardada>> {
    st.db
        .con(move |c| plantillas::obtener(c, id))
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::no_encontrado("La plantilla no existe"))
}

pub async fn crear_plantilla(
    State(st): State<Estado>,
    Json(d): Json<plantillas::DatosPlantilla>,
) -> ApiResult<Json<Value>> {
    let (id, avisos) = st
        .db
        .con(move |c| {
            let id = plantillas::crear(c, &d)?;
            Ok((id, plantillas::revisar(&d.html)?.1))
        })
        .await?;
    Ok(Json(json!({ "id": id, "avisos": avisos })))
}

pub async fn actualizar_plantilla(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Json(d): Json<plantillas::DatosPlantilla>,
) -> ApiResult<Json<Value>> {
    let (ok, avisos) = st
        .db
        .con(move |c| {
            let ok = plantillas::actualizar(c, id, &d)?;
            Ok((ok, plantillas::revisar(&d.html)?.1))
        })
        .await?;
    encontrado(ok, "La plantilla")?;
    Ok(Json(json!({ "avisos": avisos })))
}

pub async fn borrar_plantilla(
    State(st): State<Estado>,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let ok = st.db.con(move |c| plantillas::borrar(c, id)).await?;
    encontrado(ok, "La plantilla")
}

pub async fn marcadores() -> Json<Value> {
    let lista: Vec<Value> = plantillas::MARCADORES
        .iter()
        .map(|(nombre, descripcion)| json!({ "nombre": nombre, "descripcion": descripcion }))
        .collect();
    Json(Value::Array(lista))
}

#[derive(Deserialize)]
pub struct VistaPrevia {
    html: String,
}

/// Rellena un HTML de plantilla con una factura de ejemplo, sin guardarlo.
pub async fn vista_previa(Json(v): Json<VistaPrevia>) -> ApiResult<Json<Value>> {
    let (p, avisos) = plantillas::revisar(&v.html)?;
    let html = p.rellenar(&facturas::contexto(&facturas::factura_ejemplo()));
    Ok(Json(json!({ "html": html, "avisos": avisos })))
}

/// Convierte un Excel, `.ods`, `.odt` o HTML subido en una plantilla (sin guardarla).
pub async fn convertir(
    State(st): State<Estado>,
    mut multipart: Multipart,
) -> ApiResult<Json<generar_plantillas::Resultado>> {
    let mut fichero = None;
    while let Some(campo) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::peticion(format!("Error al recibir el fichero: {e}")))?
    {
        if campo.name() == Some("fichero") {
            let nombre = campo.file_name().unwrap_or("plantilla").to_string();
            let datos = campo
                .bytes()
                .await
                .map_err(|e| ApiError::peticion(format!("Error al recibir el fichero: {e}")))?;
            fichero = Some((nombre, datos));
        }
    }
    let (nombre, datos) =
        fichero.ok_or_else(|| ApiError::peticion("No se ha recibido ningún fichero"))?;
    let mut r = tokio::task::spawn_blocking(move || generar_plantillas::convertir(&nombre, &datos))
        .await
        .map_err(|e| anyhow::anyhow!("la conversión terminó de forma inesperada: {e}"))??;
    // Nombre que no choque con las plantillas que ya hay: «Factura», «Factura (2)»…
    let base = r.nombre.clone();
    r.nombre = st
        .db
        .con(move |c| {
            let existentes: Vec<String> = plantillas::listar(c)?
                .into_iter()
                .map(|p| p.nombre.to_lowercase())
                .collect();
            let mut nombre = base.clone();
            let mut n = 2;
            while existentes.contains(&nombre.to_lowercase()) {
                nombre = format!("{base} ({n})");
                n += 1;
            }
            Ok(nombre)
        })
        .await?;
    Ok(Json(r))
}
