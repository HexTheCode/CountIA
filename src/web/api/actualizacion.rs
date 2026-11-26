//! Actualizaciones: estado, comprobación manual e instalación (ver [`crate::actualizar`]).

use crate::actualizar::{self, Manifiesto};
use crate::web::Estado;
use crate::web::error::{ApiError, ApiResult};
use axum::Json;
use axum::extract::State;
use serde::Serialize;
use std::time::{Duration, Instant};

/// Cada cuánto se comprueba si hay versión nueva (si está activado en los ajustes).
pub const CADA: Duration = Duration::from_secs(24 * 3600);

#[derive(Serialize)]
pub struct Novedad {
    version: String,
    notas: String,
}

#[derive(Serialize)]
pub struct Respuesta {
    version_actual: &'static str,
    buscar_automaticamente: bool,
    /// Solo en Windows: las versiones publicadas son `.exe`.
    puede_instalar: bool,
    disponible: Option<Novedad>,
    comprobado: Option<String>,
    error: Option<String>,
    instalando: bool,
}

fn respuesta(st: &Estado) -> Respuesta {
    let s = st
        .actualizacion
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Respuesta {
        version_actual: crate::VERSION,
        buscar_automaticamente: st
            .config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .buscar_actualizaciones,
        puede_instalar: cfg!(windows),
        disponible: s.disponible.map(|m| Novedad {
            version: m.version,
            notas: m.notas,
        }),
        comprobado: s.comprobado,
        error: s.error,
        instalando: s.instalando,
    }
}

pub async fn obtener(State(st): State<Estado>) -> Json<Respuesta> {
    Json(respuesta(&st))
}

pub async fn comprobar(State(st): State<Estado>) -> Json<Respuesta> {
    buscar(&st).await;
    Json(respuesta(&st))
}

/// Consulta la última versión publicada y guarda el resultado en el estado.
pub async fn buscar(st: &Estado) {
    let r = tokio::task::spawn_blocking(|| actualizar::buscar(crate::VERSION)).await;
    let mut s = st.actualizacion.lock().unwrap_or_else(|e| e.into_inner());
    s.ultima = Some(Instant::now());
    s.comprobado = Some(chrono::Local::now().format("%d/%m/%Y %H:%M").to_string());
    match r {
        Ok(Ok(m)) => {
            // Una versión con firma no válida no se vuelve a ofrecer, y su error sigue a la vista
            // mientras siga siendo la última publicada.
            let rechazada = m
                .as_ref()
                .is_some_and(|m| s.rechazada.as_deref() == Some(&m.version));
            if !rechazada {
                if let Some(m) = &m {
                    tracing::info!("hay una versión nueva de CountIA: {}", m.version);
                }
                s.disponible = m;
                s.error = None;
            }
        }
        Ok(Err(e)) => s.error = Some(mayuscula(&format!("{e:#}"))),
        Err(e) => s.error = Some(format!("Error interno al buscar actualizaciones: {e}")),
    }
}

/// Comprobación periódica en segundo plano: cada hora mira si toca (una vez al día).
pub async fn tarea_diaria(st: Estado) {
    tokio::time::sleep(Duration::from_secs(30)).await;
    let mut cada_hora = tokio::time::interval(Duration::from_secs(3600));
    loop {
        cada_hora.tick().await;
        let activado = st
            .config
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .buscar_actualizaciones;
        let toca = st
            .actualizacion
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ultima
            .is_none_or(|u| u.elapsed() >= CADA);
        if activado && toca {
            buscar(&st).await;
        }
    }
}

#[derive(Serialize)]
pub struct Instalada {
    version: String,
}

/// Descarga, verifica e instala la versión disponible y reinicia CountIA.
pub async fn instalar(State(st): State<Estado>) -> ApiResult<Json<Instalada>> {
    if !cfg!(windows) {
        return Err(ApiError::peticion(
            "La actualización automática solo está disponible en Windows",
        ));
    }
    let m = {
        let mut s = st.actualizacion.lock().unwrap_or_else(|e| e.into_inner());
        if s.instalando {
            return Err(ApiError::peticion("La actualización ya se está instalando"));
        }
        let m = s
            .disponible
            .clone()
            .ok_or_else(|| ApiError::peticion("No hay ninguna versión nueva que instalar"))?;
        s.instalando = true;
        s.error = None;
        m
    };

    let r = instalar_version(&st, m.clone()).await;
    let mut s = st.actualizacion.lock().unwrap_or_else(|e| e.into_inner());
    s.instalando = false;
    if let Err(e) = r {
        let msg = mayuscula(&format!("{e:#}"));
        tracing::error!("no se pudo instalar la actualización {}: {msg}", m.version);
        if e.is::<actualizar::FirmaNoValida>() {
            s.rechazada = Some(m.version.clone());
            s.disponible = None;
        }
        s.error = Some(msg.clone());
        return Err(ApiError::peticion(msg));
    }
    drop(s);

    // Se cierra un poco después, para que esta respuesta llegue al navegador. La versión nueva
    // ya está arrancando y espera a que esta termine.
    tracing::info!("actualización {} instalada; reiniciando", m.version);
    let apagado = st.apagado.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        let _ = apagado.send(true);
    });
    Ok(Json(Instalada { version: m.version }))
}

async fn instalar_version(st: &Estado, m: Manifiesto) -> anyhow::Result<()> {
    let descarga = m.clone();
    let exe_nuevo = tokio::task::spawn_blocking(move || actualizar::descargar(&descarga)).await??;

    // Copia de la BD antes de cambiar de versión (las migraciones nuevas se aplican al arrancar).
    let destino = st
        .rutas
        .copias
        .join(format!("countia-antes-de-v{}.db", m.version));
    st.db
        .con(move |c| {
            let _ = std::fs::remove_file(&destino);
            crate::copias::volcar(c, &destino)
        })
        .await?;

    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        actualizar::sustituir_exe(&exe, &exe_nuevo)?;
        actualizar::relanzar(&exe).map_err(|e| {
            e.context(
                "La versión nueva está instalada, pero no se pudo reiniciar CountIA. \
                 Ciérralo (icono junto al reloj → Salir) y vuelve a abrirlo",
            )
        })
    })
    .await??;
    Ok(())
}

fn mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
