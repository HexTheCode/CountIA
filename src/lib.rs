//! CountIA: pequeña herramienta de contabilidad local para autónomos y pymes.
//!
//! El binario (`src/main.rs`) es una capa fina sobre [`app::ejecutar`]. Toda la lógica vive en
//! esta biblioteca para que los tests de integración puedan usarla directamente.

pub mod actualizar;
pub mod app;
#[cfg(windows)]
pub mod bandeja;
pub mod categorias;
pub mod config;
pub mod copias;
pub mod db;
pub mod facturas;
pub mod generar_plantillas;
pub mod importar;
pub mod logging;
pub mod movimientos;
pub mod paths;
pub mod plataforma;
pub mod reglas;
pub mod resumen;
pub mod texto;
pub mod web;

/// Nombre visible de la aplicación (título web, bandeja, registro, LÉEME…).
pub const NOMBRE_APP: &str = "CountIA";
/// Versión del crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
