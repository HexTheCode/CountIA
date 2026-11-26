//! Funciones que dependen del sistema operativo.
//!
//! En Windows:
//! - Instalación: se copia el `.exe` a `%LOCALAPPDATA%\Programs\CountIA\CountIA.exe` y se crean
//!   accesos directos en el menú Inicio y en el escritorio.
//! - Arranque automático: valor `CountIA` en `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! - Avisos al usuario con `MessageBox` (en release no hay consola).
//!
//! En el resto de sistemas el arranque automático no está disponible y los avisos van a la consola.

use anyhow::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod windows;

/// Nombre del ejecutable instalado.
pub const NOMBRE_EXE: &str = "CountIA.exe";

/// Estado de la instalación, para la página de ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EstadoInstalacion {
    /// CountIA arranca al encender el ordenador.
    pub autoarranque: bool,
    /// El programa en marcha es la copia instalada. Si no lo es (p. ej. una versión nueva abierta
    /// desde Descargas), al activar el arranque automático se instala esta versión.
    pub instalada: bool,
}

/// Resultado de [`desinstalar`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desinstalacion {
    /// Carpeta del programa instalado.
    pub carpeta: PathBuf,
    /// `false` si no se pudo borrar el programa porque es el que está en marcha.
    pub programa_borrado: bool,
}

/// `None` si el sistema no admite instalación ni arranque automático (fuera de Windows).
pub fn estado() -> Option<EstadoInstalacion> {
    #[cfg(windows)]
    {
        windows::estado()
            .map_err(|e| tracing::warn!("no se pudo leer el estado de la instalación: {e:#}"))
            .ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Activar instala esta versión de CountIA (copia, accesos directos y arranque automático).
/// Desactivar solo quita el arranque automático.
pub fn cambiar_autoarranque(activar: bool) -> Result<()> {
    if activar {
        instalar().map(|_| ())
    } else {
        quitar_autoarranque()
    }
}

/// Instala el programa en marcha y activa el arranque automático. Devuelve la ruta del `.exe`
/// instalado.
pub fn instalar() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        windows::instalar()
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!("La instalación y el arranque automático solo están disponibles en Windows")
    }
}

fn quitar_autoarranque() -> Result<()> {
    #[cfg(windows)]
    {
        windows::quitar_autoarranque()
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!("El arranque automático solo está disponible en Windows")
    }
}

/// Quita el arranque automático, los accesos directos y, si no está en marcha, el programa
/// instalado. Los datos (`%APPDATA%\CountIA`) no se tocan nunca.
pub fn desinstalar() -> Result<Desinstalacion> {
    #[cfg(windows)]
    {
        windows::desinstalar()
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!("La desinstalación solo está disponible en Windows")
    }
}

/// Muestra un mensaje al usuario: ventana de aviso en Windows, consola en el resto.
pub fn mensaje(texto: &str, es_error: bool) {
    #[cfg(windows)]
    windows::mensaje(texto, es_error);
    #[cfg(not(windows))]
    if es_error {
        eprintln!("{texto}");
    } else {
        println!("{texto}");
    }
}

/// Ruta del `.exe` instalado dentro de la carpeta local de datos de aplicaciones
/// (`%LOCALAPPDATA%`), donde un usuario puede instalar sin permisos de administrador.
pub fn ruta_instalacion(datos_locales: &Path) -> PathBuf {
    datos_locales
        .join("Programs")
        .join(crate::NOMBRE_APP)
        .join(NOMBRE_EXE)
}

/// Orden para el arranque automático: la ruta entre comillas, porque puede contener espacios.
pub fn orden_arranque(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Compara dos rutas como lo hace Windows: sin distinguir mayúsculas y sin importar si el
/// separador es `\` o `/`.
pub fn misma_ruta(a: &Path, b: &Path) -> bool {
    let normalizar = |p: &Path| {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        p.to_string_lossy().replace('/', "\\").to_lowercase()
    };
    normalizar(a) == normalizar(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruta_y_orden() {
        let exe = ruta_instalacion(Path::new("C:/Users/Ana López/AppData/Local"));
        assert!(exe.ends_with("Programs/CountIA/CountIA.exe"));
        assert_eq!(
            orden_arranque(Path::new("C:/Archivos de programa/CountIA.exe")),
            "\"C:/Archivos de programa/CountIA.exe\""
        );
    }

    #[test]
    fn rutas_iguales_sin_mayusculas() {
        assert!(misma_ruta(
            Path::new("C:/Users/Ana/CountIA.exe"),
            Path::new("c:\\users\\ana\\countia.EXE")
        ));
        assert!(!misma_ruta(
            Path::new("C:/Users/Ana/CountIA.exe"),
            Path::new("C:/Users/Ana/Downloads/CountIA.exe")
        ));
    }

    #[cfg(not(windows))]
    #[test]
    fn fuera_de_windows_no_hay_instalacion() {
        assert_eq!(estado(), None);
        assert!(cambiar_autoarranque(true).is_err());
        assert!(desinstalar().is_err());
    }
}
