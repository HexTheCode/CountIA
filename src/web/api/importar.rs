//! Importación en dos pasos: vista previa (se analiza y se guarda en memoria) y confirmación.

use crate::importar::guardar::{self, Resultado};
use crate::importar::{self, Analisis, ErrorFila, perfil};
use crate::reglas::Motor;
use crate::texto::normalizar;
use crate::web::Estado;
use crate::web::error::{ApiError, ApiResult};
use axum::Json;
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const CADUCIDAD: Duration = Duration::from_secs(30 * 60);
const MAX_PENDIENTES: usize = 10;
const FILAS_VISTA_PREVIA: usize = 25;
const MAX_ERRORES_MOSTRADOS: usize = 200;

pub struct Pendiente {
    fichero: String,
    sha256: String,
    analisis: Analisis,
    creado: Instant,
}

#[derive(Serialize)]
pub struct FilaPrevia {
    fila: usize,
    fecha: String,
    concepto: String,
    importe_cent: i64,
    saldo_cent: Option<i64>,
    categoria: Option<String>,
    duplicado: bool,
}

#[derive(Serialize)]
pub struct VistaPrevia {
    token: String,
    fichero: String,
    formato: importar::Formato,
    codificacion: &'static str,
    perfil: String,
    movimientos: usize,
    duplicados: usize,
    nuevos: usize,
    ignoradas: usize,
    total_errores: usize,
    errores: Vec<ErrorFila>,
    filas: Vec<FilaPrevia>,
}

pub async fn previsualizar(
    State(st): State<Estado>,
    mut multipart: Multipart,
) -> ApiResult<Json<VistaPrevia>> {
    let mut fichero = None;
    while let Some(campo) = multipart
        .next_field()
        .await
        .map_err(|e| ApiError::peticion(format!("Error al recibir el fichero: {e}")))?
    {
        if campo.name() == Some("fichero") {
            let nombre = campo.file_name().unwrap_or("extracto").to_string();
            let datos = campo
                .bytes()
                .await
                .map_err(|e| ApiError::peticion(format!("Error al recibir el fichero: {e}")))?;
            fichero = Some((nombre, datos));
        }
    }
    let (nombre, datos) =
        fichero.ok_or_else(|| ApiError::peticion("No se ha recibido ningún fichero"))?;

    let (analisis, vista) = st
        .db
        .con(move |conn| {
            let perfiles = perfil::cargar(conn)?;
            let analisis =
                importar::analizar(&datos, &perfiles).map_err(crate::web::error::validacion)?;
            let vista = construir_vista(conn, &nombre, &analisis)?;
            Ok((
                Pendiente {
                    fichero: nombre,
                    sha256: importar::sha256_hex(&datos),
                    analisis,
                    creado: Instant::now(),
                },
                vista,
            ))
        })
        .await?;

    let mut pend = st.pendientes.lock().unwrap_or_else(|e| e.into_inner());
    purgar(&mut pend);
    pend.insert(vista.token.clone(), analisis);
    Ok(Json(vista))
}

fn construir_vista(conn: &Connection, nombre: &str, a: &Analisis) -> anyhow::Result<VistaPrevia> {
    let motor = Motor::cargar(conn)?;
    let nombres: HashMap<i64, String> = crate::categorias::listar(conn)?
        .into_iter()
        .map(|c| (c.id, c.nombre))
        .collect();
    let mut existe =
        conn.prepare_cached("SELECT EXISTS(SELECT 1 FROM movimientos WHERE huella = ?1)")?;
    let mut duplicados = 0;
    let mut filas = Vec::new();
    for m in &a.movimientos {
        let dup: bool = existe.query_row([&m.huella], |r| r.get(0))?;
        duplicados += dup as usize;
        if filas.len() < FILAS_VISTA_PREVIA {
            filas.push(FilaPrevia {
                fila: m.fila,
                fecha: m.fecha.to_string(),
                concepto: m.concepto.clone(),
                importe_cent: m.importe_cent,
                saldo_cent: m.saldo_cent,
                categoria: motor
                    .clasificar(&normalizar(&m.concepto), m.importe_cent)
                    .and_then(|(c, _)| nombres.get(&c).cloned()),
                duplicado: dup,
            });
        }
    }
    let token = importar::sha256_hex(
        format!(
            "{nombre}{}{:?}",
            a.movimientos.len(),
            std::time::SystemTime::now()
        )
        .as_bytes(),
    )[..32]
        .to_string();
    Ok(VistaPrevia {
        token,
        fichero: nombre.to_string(),
        formato: a.formato,
        codificacion: a.codificacion,
        perfil: a.perfil.clone(),
        movimientos: a.movimientos.len(),
        duplicados,
        nuevos: a.movimientos.len() - duplicados,
        ignoradas: a.ignoradas,
        total_errores: a.errores.len(),
        errores: a
            .errores
            .iter()
            .take(MAX_ERRORES_MOSTRADOS)
            .cloned()
            .collect(),
        filas,
    })
}

/// Descarta una vista previa que el usuario ha cancelado (si ya no está, no pasa nada).
pub async fn descartar(State(st): State<Estado>, Path(token): Path<String>) -> StatusCode {
    st.pendientes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&token);
    StatusCode::NO_CONTENT
}

/// Nombre del fichero de una vista previa que aún no se ha guardado ni cancelado, si la hay.
/// Lo usa la ventana para preguntar antes de cerrar.
pub fn sin_guardar(st: &Estado) -> Option<String> {
    let mut pend = st.pendientes.lock().unwrap_or_else(|e| e.into_inner());
    pend.retain(|_, p| p.creado.elapsed() < CADUCIDAD);
    pend.values()
        .max_by_key(|p| p.creado)
        .map(|p| p.fichero.clone())
}

fn purgar(pend: &mut HashMap<String, Pendiente>) {
    pend.retain(|_, p| p.creado.elapsed() < CADUCIDAD);
    while pend.len() >= MAX_PENDIENTES {
        let Some(viejo) = pend
            .iter()
            .min_by_key(|(_, p)| p.creado)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        pend.remove(&viejo);
    }
}

#[derive(Deserialize)]
pub struct Confirmacion {
    token: String,
}

pub async fn confirmar(
    State(st): State<Estado>,
    Json(c): Json<Confirmacion>,
) -> ApiResult<Json<Resultado>> {
    let p = st
        .pendientes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&c.token)
        .ok_or_else(|| {
            ApiError::peticion("La vista previa ha caducado. Vuelve a seleccionar el fichero.")
        })?;
    let r = st
        .db
        .con(move |conn| {
            let motor = Motor::cargar(conn)?;
            guardar::guardar(conn, &p.fichero, &p.sha256, &p.analisis, &|c, i| {
                motor.clasificar(c, i)
            })
        })
        .await?;
    Ok(Json(r))
}

#[derive(Serialize)]
pub struct Importacion {
    id: i64,
    fichero: String,
    fecha: String,
    formato: String,
    perfil: String,
    filas: i64,
    nuevos: i64,
    duplicados: i64,
    errores: i64,
}

pub async fn historial(State(st): State<Estado>) -> ApiResult<Json<Vec<Importacion>>> {
    let v = st
        .db
        .con(|conn| {
            let mut s = conn.prepare(
                "SELECT id, fichero, fecha, formato, perfil, filas, nuevos, duplicados, errores
                 FROM importaciones ORDER BY id DESC LIMIT 200",
            )?;
            let v = s
                .query_map([], |r| {
                    Ok(Importacion {
                        id: r.get(0)?,
                        fichero: r.get(1)?,
                        fecha: r.get(2)?,
                        formato: r.get(3)?,
                        perfil: r.get(4)?,
                        filas: r.get(5)?,
                        nuevos: r.get(6)?,
                        duplicados: r.get(7)?,
                        errores: r.get(8)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(v)
        })
        .await?;
    Ok(Json(v))
}

pub async fn errores(
    State(st): State<Estado>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<ErrorFila>>> {
    let v = st
        .db
        .con(move |conn| {
            let mut s = conn.prepare(
                "SELECT fila, motivo, contenido FROM importacion_errores
                 WHERE importacion_id = ?1 ORDER BY fila",
            )?;
            let v = s
                .query_map([id], |r| {
                    Ok(ErrorFila {
                        fila: r.get::<_, i64>(0)? as usize,
                        motivo: r.get(1)?,
                        contenido: r.get(2)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(v)
        })
        .await?;
    Ok(Json(v))
}
