//! Servidor web local (solo `127.0.0.1`).

pub mod api;
pub mod error;
pub mod estaticos;
pub mod seguridad;
pub mod tls;

use crate::config::{Config, Modo};
use crate::db::Db;
use crate::paths::Rutas;
use anyhow::{Context, Result, bail};
use axum::Router;
use axum::extract::DefaultBodyLimit;
use std::collections::HashMap;
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use tokio::net::TcpListener;
use tokio::sync::watch;

/// Tamaño máximo de petición (los extractos bancarios ocupan muy poco).
pub const LIMITE_CUERPO: usize = 25 * 1024 * 1024;

/// Estado compartido por todos los handlers.
#[derive(Clone)]
pub struct Estado {
    pub db: Db,
    pub rutas: Arc<Rutas>,
    /// Configuración guardada (puede cambiar desde la interfaz; se aplica al reiniciar).
    pub config: Arc<RwLock<Config>>,
    /// Configuración con la que se arrancó (la que está en uso).
    pub arranque: Arc<Config>,
    /// Modo en uso: puede no coincidir con el de `arranque` (`--navegador`, o sin WebView2).
    pub modo: Modo,
    /// Puerto en el que realmente se escucha (para validar la cabecera `Host`; 0 en modo ventana).
    pub puerto: u16,
    /// Importaciones analizadas pendientes de confirmar, por token.
    pub pendientes: Arc<Mutex<HashMap<String, api::importar::Pendiente>>>,
    /// Versión nueva disponible, última comprobación, errores…
    pub actualizacion: Arc<Mutex<crate::actualizar::Situacion>>,
    /// Enviar `true` cierra el servidor (y la aplicación). Se usa al actualizar.
    pub apagado: Arc<watch::Sender<bool>>,
}

impl Estado {
    /// Estado del modo navegador, que escucha en `puerto`.
    pub fn nuevo(db: Db, rutas: Rutas, config: Config, puerto: u16) -> Self {
        Self {
            modo: Modo::Navegador,
            db,
            rutas: Arc::new(rutas),
            arranque: Arc::new(config.clone()),
            config: Arc::new(RwLock::new(config)),
            puerto,
            pendientes: Arc::default(),
            actualizacion: Arc::default(),
            apagado: Arc::new(watch::channel(false).0),
        }
    }

    /// Estado del modo ventana (sin puerto).
    pub fn ventana(db: Db, rutas: Rutas, config: Config) -> Self {
        Self {
            modo: Modo::Ventana,
            ..Self::nuevo(db, rutas, config, 0)
        }
    }

    /// El mismo estado (y las mismas tareas que lo comparten) pasado al modo navegador, para
    /// cuando la ventana no se puede abrir.
    pub fn en_navegador(self, puerto: u16) -> Self {
        Self {
            modo: Modo::Navegador,
            puerto,
            ..self
        }
    }

    /// Usa el canal de apagado de la aplicación en lugar de uno propio.
    pub fn con_apagado(mut self, apagado: Arc<watch::Sender<bool>>) -> Self {
        self.apagado = apagado;
        self
    }
}

fn rutas() -> Router<Estado> {
    Router::new()
        .nest("/api", api::rutas())
        .fallback(estaticos::servir)
        .layer(axum::middleware::from_fn(seguridad::cabeceras))
}

/// Router del servidor HTTP (modo navegador), con el filtro de `Host` y `X-CountIA`.
pub fn router(estado: Estado) -> Router {
    rutas()
        .layer(axum::middleware::from_fn_with_state(
            estado.clone(),
            seguridad::filtro,
        ))
        .layer(DefaultBodyLimit::max(LIMITE_CUERPO))
        .with_state(estado)
}

/// Router de la ventana de escritorio: le llegan las peticiones por el protocolo propio, sin red,
/// así que no hace falta el filtro de `Host` ni de `X-CountIA` (ver `escritorio::protocolo`).
pub fn router_interno(estado: Estado) -> Router {
    rutas()
        .layer(DefaultBodyLimit::max(LIMITE_CUERPO))
        .with_state(estado)
}

/// Abre el puerto en `127.0.0.1` (nunca en `0.0.0.0`).
pub async fn escuchar(puerto: u16) -> Result<TcpListener> {
    let dir = SocketAddr::from((Ipv4Addr::LOCALHOST, puerto));
    match TcpListener::bind(dir).await {
        Ok(l) => Ok(l),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => bail!(
            "El puerto {puerto} está ocupado por otro programa. \
             Cambia el puerto en config.toml y vuelve a abrir CountIA."
        ),
        Err(e) => Err(e).with_context(|| format!("no se pudo abrir el puerto {puerto}")),
    }
}

/// Sirve por HTTP hasta que se complete `apagado`.
pub async fn servir_http(
    listener: TcpListener,
    estado: Estado,
    apagado: impl Future<Output = ()> + Send + 'static,
) -> Result<()> {
    axum::serve(listener, router(estado))
        .with_graceful_shutdown(apagado)
        .await
        .context("error en el servidor web")
}
