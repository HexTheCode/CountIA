//! Ajustes, copias de seguridad y perfiles de banco.

use crate::config::{Config, Modo};
use crate::copias::{self, Copia};
use crate::importar::perfil::{ConfigPerfil, FormatoPerfil};
use crate::web::Estado;
use crate::web::error::{ApiError, ApiResult, validacion};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{ErrorCode, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// --- Ajustes ---------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Ajustes {
    #[serde(flatten)]
    config: Config,
    carpeta_datos: String,
    version: &'static str,
    /// `null` si el sistema no lo admite (fuera de Windows).
    autoarranque: Option<bool>,
    /// El programa en marcha es la copia instalada; `null` fuera de Windows.
    instalada: Option<bool>,
    /// Hay cambios guardados que se aplicarán al reiniciar.
    reinicio_pendiente: bool,
}

fn ajustes(st: &Estado) -> Ajustes {
    let config = st.config.read().unwrap_or_else(|e| e.into_inner()).clone();
    let instalacion = crate::plataforma::estado();
    Ajustes {
        reinicio_pendiente: config.modo != st.arranque.modo
            || config.puerto != st.arranque.puerto
            || config.https != st.arranque.https,
        config,
        carpeta_datos: st.rutas.datos.display().to_string(),
        version: crate::VERSION,
        autoarranque: instalacion.map(|i| i.autoarranque),
        instalada: instalacion.map(|i| i.instalada),
    }
}

pub async fn obtener(State(st): State<Estado>) -> Json<Ajustes> {
    Json(ajustes(&st))
}

#[derive(Deserialize)]
pub struct CambioAjustes {
    modo: Option<Modo>,
    puerto: Option<u16>,
    https: Option<bool>,
    abrir_navegador: Option<bool>,
    buscar_actualizaciones: Option<bool>,
    autoarranque: Option<bool>,
}

pub async fn guardar(
    State(st): State<Estado>,
    Json(c): Json<CambioAjustes>,
) -> ApiResult<Json<Ajustes>> {
    let mut nueva = st.config.read().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(m) = c.modo {
        nueva.modo = m;
    }
    if let Some(p) = c.puerto {
        if p < 1024 {
            return Err(ApiError::peticion(
                "El puerto debe estar entre 1024 y 65535",
            ));
        }
        nueva.puerto = p;
    }
    if let Some(h) = c.https {
        nueva.https = h;
    }
    if let Some(a) = c.abrir_navegador {
        nueva.abrir_navegador = a;
    }
    if let Some(b) = c.buscar_actualizaciones {
        nueva.buscar_actualizaciones = b;
    }
    nueva.guardar(&st.rutas.config)?;
    *st.config.write().unwrap_or_else(|e| e.into_inner()) = nueva;

    if let Some(a) = c.autoarranque {
        crate::plataforma::cambiar_autoarranque(a)
            .map_err(|e| ApiError::peticion(format!("{e:#}")))?;
    }
    Ok(Json(ajustes(&st)))
}

// --- Copias ----------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct ListaCopias {
    carpeta: String,
    conservar: usize,
    copias: Vec<Copia>,
}

pub async fn listar_copias(State(st): State<Estado>) -> ApiResult<Json<ListaCopias>> {
    Ok(Json(ListaCopias {
        carpeta: st.rutas.copias.display().to_string(),
        conservar: copias::CONSERVAR,
        copias: copias::listar(&st.rutas.copias)?,
    }))
}

pub async fn exportar_copia(State(st): State<Estado>) -> ApiResult<Response> {
    let dir = st.rutas.copias.clone();
    let datos = st.db.con(move |c| copias::exportar(c, &dir)).await?;
    let nombre = format!(
        "countia-copia-{}.db",
        chrono::Local::now().format("%Y-%m-%d-%H%M")
    );
    tracing::info!("copia exportada ({} bytes)", datos.len());
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nombre}\""),
            ),
        ],
        datos,
    )
        .into_response())
}

// --- Perfiles de banco -----------------------------------------------------------------------

#[derive(Serialize)]
pub struct PerfilApi {
    id: i64,
    nombre: String,
    formato: String,
    config: Value,
    activo: bool,
}

#[derive(Deserialize)]
pub struct DatosPerfil {
    nombre: String,
    formato: String,
    config: Value,
    #[serde(default = "verdadero")]
    activo: bool,
}

fn verdadero() -> bool {
    true
}

/// Valida y normaliza un perfil. Devuelve `(nombre, formato, config_json)`.
fn validar_perfil(d: &DatosPerfil) -> anyhow::Result<(String, String, String)> {
    let nombre = d.nombre.trim().to_string();
    if nombre.is_empty() {
        return Err(validacion("El perfil necesita un nombre"));
    }
    if !matches!(d.formato.as_str(), "auto" | "csv" | "xml" | "excel") {
        return Err(validacion("Formato no válido (auto, csv, xml o excel)"));
    }
    let config: ConfigPerfil = serde_json::from_value(d.config.clone())
        .map_err(|e| validacion(format!("Configuración no válida: {e}")))?;
    if let Some(s) = config.separador
        && !s.is_ascii()
    {
        return Err(validacion(
            "El separador debe ser un carácter simple (; , | …)",
        ));
    }
    let formato = FormatoPerfil::desde_texto(&d.formato)
        .como_texto()
        .to_string();
    Ok((nombre, formato, serde_json::to_string(&config)?))
}

fn nombre_repetido(e: rusqlite::Error) -> anyhow::Error {
    match e.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => validacion("Ya existe un perfil con ese nombre"),
        _ => e.into(),
    }
}

pub async fn listar_perfiles(State(st): State<Estado>) -> ApiResult<Json<Vec<PerfilApi>>> {
    let v = st
        .db
        .con(|c| {
            let mut s = c.prepare(
                "SELECT id, nombre, formato, config, activo FROM perfiles_banco ORDER BY id",
            )?;
            let v = s
                .query_map([], |r| {
                    let config: String = r.get(3)?;
                    Ok(PerfilApi {
                        id: r.get(0)?,
                        nombre: r.get(1)?,
                        formato: r.get(2)?,
                        config: serde_json::from_str(&config).unwrap_or(Value::String(config)),
                        activo: r.get(4)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(v)
        })
        .await?;
    Ok(Json(v))
}

pub async fn crear_perfil(
    State(st): State<Estado>,
    Json(d): Json<DatosPerfil>,
) -> ApiResult<Json<Value>> {
    let id = st
        .db
        .con(move |c| {
            let (nombre, formato, config) = validar_perfil(&d)?;
            c.execute(
                "INSERT INTO perfiles_banco (nombre, formato, config, activo) VALUES (?1, ?2, ?3, ?4)",
                params![nombre, formato, config, d.activo],
            )
            .map_err(nombre_repetido)?;
            Ok(c.last_insert_rowid())
        })
        .await?;
    Ok(Json(json!({ "id": id })))
}

pub async fn actualizar_perfil(
    State(st): State<Estado>,
    Path(id): Path<i64>,
    Json(d): Json<DatosPerfil>,
) -> ApiResult<StatusCode> {
    let n = st
        .db
        .con(move |c| {
            let (nombre, formato, config) = validar_perfil(&d)?;
            c.execute(
                "UPDATE perfiles_banco SET nombre = ?1, formato = ?2, config = ?3, activo = ?4
                 WHERE id = ?5",
                params![nombre, formato, config, d.activo, id],
            )
            .map_err(nombre_repetido)
        })
        .await?;
    if n == 0 {
        return Err(ApiError::no_encontrado("El perfil no existe"));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn borrar_perfil(State(st): State<Estado>, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    let n = st
        .db
        .con(move |c| Ok(c.execute("DELETE FROM perfiles_banco WHERE id = ?1", [id])?))
        .await?;
    if n == 0 {
        return Err(ApiError::no_encontrado("El perfil no existe"));
    }
    Ok(StatusCode::NO_CONTENT)
}
