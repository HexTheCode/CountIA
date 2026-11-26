//! Rutas de la carpeta de datos.
//!
//! - Windows: `%APPDATA%\CountIA\`
//! - Linux: `~/.local/share/CountIA/`
//!
//! La variable de entorno `COUNTIA_DATA_DIR` permite usar otra carpeta (desarrollo y pruebas).

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Rutas {
    pub datos: PathBuf,
    pub bd: PathBuf,
    pub copias: PathBuf,
    pub logs: PathBuf,
    pub config: PathBuf,
    pub tls: PathBuf,
    pub bloqueo: PathBuf,
}

impl Rutas {
    /// Calcula las rutas a partir de la variable `COUNTIA_DATA_DIR` o de la carpeta estándar
    /// del sistema operativo.
    pub fn detectar() -> Result<Self> {
        if let Some(dir) = std::env::var_os("COUNTIA_DATA_DIR") {
            return Ok(Self::en(PathBuf::from(dir)));
        }
        let base = directories::BaseDirs::new()
            .context("no se pudo localizar la carpeta de datos del usuario")?;
        Ok(Self::en(base.data_dir().join(crate::NOMBRE_APP)))
    }

    /// Rutas dentro de una carpeta concreta.
    pub fn en(datos: impl AsRef<Path>) -> Self {
        let datos = datos.as_ref().to_path_buf();
        Self {
            bd: datos.join("countia.db"),
            copias: datos.join("copias"),
            logs: datos.join("logs"),
            config: datos.join("config.toml"),
            tls: datos.join("tls"),
            bloqueo: datos.join("countia.lock"),
            datos,
        }
    }

    /// Crea las carpetas necesarias si no existen.
    pub fn crear_carpetas(&self) -> Result<()> {
        for dir in [&self.datos, &self.copias, &self.logs, &self.tls] {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("no se pudo crear la carpeta {}", dir.display()))?;
        }
        Ok(())
    }
}
