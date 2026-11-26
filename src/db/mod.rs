//! Acceso a SQLite.
//!
//! Hay una única conexión protegida por un `Mutex`: la aplicación tiene un solo usuario y
//! SQLite serializa las escrituras igualmente. Desde código async se usa [`Db::con`], que
//! ejecuta el cierre en un hilo de `spawn_blocking`.

pub mod migraciones;

use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    /// Abre (o crea) la base de datos y aplica las migraciones pendientes.
    pub fn abrir(ruta: &Path) -> Result<Self> {
        let conn = Connection::open(ruta)
            .with_context(|| format!("abriendo la base de datos {}", ruta.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::preparar(conn)
    }

    /// Base de datos en memoria (tests).
    pub fn en_memoria() -> Result<Self> {
        Self::preparar(Connection::open_in_memory()?)
    }

    fn preparar(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migraciones::aplicar(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Acceso síncrono a la conexión.
    pub fn bloquear(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ejecuta `f` con la conexión en un hilo bloqueante.
    pub async fn con<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Connection) -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut guard)
        })
        .await
        .context("la tarea de base de datos terminó de forma inesperada")?
    }
}
