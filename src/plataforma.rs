//! Funciones que dependen del sistema operativo.
//!
//! En Windows (fase 6) se implementará el arranque automático con el registro
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`). En el resto de sistemas no está
//! disponible.

use anyhow::{Result, bail};

/// `Some(activo)` si el sistema admite el arranque automático; `None` si no.
pub fn autoarranque_activo() -> Option<bool> {
    None
}

pub fn cambiar_autoarranque(_activar: bool) -> Result<()> {
    bail!("El arranque automático solo está disponible en Windows")
}
