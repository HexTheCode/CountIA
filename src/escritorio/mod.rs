//! Aplicación de escritorio: ventana propia (Tauri 2) en lugar de una pestaña del navegador.
//!
//! De momento solo el [`protocolo`] que conecta la ventana con el router de axum; la ventana
//! llega en la fase 2 de `docs/plan-tauri.md`.

pub mod protocolo;
