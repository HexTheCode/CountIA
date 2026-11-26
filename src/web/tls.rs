//! HTTPS opcional con un certificado autofirmado generado en el primer arranque.
//!
//! El navegador mostrará una advertencia de certificado (no está firmado por ninguna autoridad);
//! es esperable para un servidor que solo escucha en `127.0.0.1`.
//! Se usa el proveedor criptográfico `ring` (y no `aws-lc-rs`) para poder compilar para
//! Windows desde Linux sin cmake ni nasm.

use super::{Estado, router};
use anyhow::{Context, Result};
use axum_server::tls_rustls::RustlsConfig;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::net::TcpListener;

/// Devuelve `(cert.pem, key.pem)`, generándolos si no existen.
pub fn certificado(dir: &Path) -> Result<(PathBuf, PathBuf)> {
    let cert = dir.join("cert.pem");
    let clave = dir.join("key.pem");
    if cert.exists() && clave.exists() {
        return Ok((cert, clave));
    }
    std::fs::create_dir_all(dir)?;
    let generado =
        rcgen::generate_simple_self_signed(vec!["localhost".to_string(), "127.0.0.1".to_string()])
            .context("generando el certificado autofirmado")?;
    std::fs::write(&cert, generado.cert.pem())?;
    std::fs::write(&clave, generado.signing_key.serialize_pem())?;
    tracing::info!("certificado autofirmado generado en {}", dir.display());
    Ok((cert, clave))
}

pub async fn servir_https(
    listener: TcpListener,
    estado: Estado,
    apagado: impl Future<Output = ()> + Send + 'static,
) -> Result<()> {
    // Puede fallar si ya estaba instalado: no importa.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (cert, clave) = certificado(&estado.rutas.tls)?;
    let config = RustlsConfig::from_pem_file(cert, clave)
        .await
        .context("cargando el certificado HTTPS")?;
    let handle = axum_server::Handle::new();
    let h = handle.clone();
    tokio::spawn(async move {
        apagado.await;
        h.graceful_shutdown(Some(Duration::from_secs(5)));
    });
    axum_server::tls_rustls::from_tcp_rustls(listener.into_std()?, config)?
        .handle(handle)
        .serve(router(estado).into_make_service())
        .await
        .context("error en el servidor HTTPS")
}

#[cfg(test)]
mod tests {
    #[test]
    fn genera_y_reutiliza() {
        let dir = tempfile::tempdir().unwrap();
        let (c, k) = super::certificado(dir.path()).unwrap();
        let pem = std::fs::read_to_string(&c).unwrap();
        assert!(pem.starts_with("-----BEGIN CERTIFICATE-----"));
        assert!(std::fs::read_to_string(&k).unwrap().contains("PRIVATE KEY"));
        super::certificado(dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&c).unwrap(), pem);
    }
}
