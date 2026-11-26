//! Arranque de la aplicación: línea de comandos, instancia única, BD y servidor.

use crate::config::Config;
use crate::db::Db;
use crate::paths::Rutas;
use crate::web::{self, Estado};
use crate::{NOMBRE_APP, VERSION, logging};
use anyhow::{Context, Result, bail};
use std::fs::File;
use tokio::sync::watch;

const AYUDA: &str = "\
CountIA — contabilidad local

Uso:
  countia               Arranca la aplicación
  countia --install     Arrancar CountIA al encender Windows
  countia --uninstall   Dejar de arrancar CountIA al encender Windows
  countia --version     Muestra la versión
";

/// Punto de entrada. `args` no incluye el nombre del programa.
pub fn ejecutar(args: Vec<String>) -> Result<()> {
    match args.first().map(String::as_str) {
        None => arrancar(),
        Some("--install") => autoarranque(true),
        Some("--uninstall") => autoarranque(false),
        Some("--version" | "-V") => {
            println!("{NOMBRE_APP} {VERSION}");
            Ok(())
        }
        Some("--help" | "-h") => {
            print!("{AYUDA}");
            Ok(())
        }
        Some(otro) => bail!("Opción desconocida: {otro}\n\n{AYUDA}"),
    }
}

fn autoarranque(_activar: bool) -> Result<()> {
    bail!("El arranque automático solo está disponible en Windows")
}

fn arrancar() -> Result<()> {
    let rutas = Rutas::detectar()?;
    rutas.crear_carpetas()?;
    let _guard_logs = logging::iniciar(&rutas.logs)?;
    tracing::info!(
        "arrancando {NOMBRE_APP} {VERSION}; datos en {}",
        rutas.datos.display()
    );

    let config = Config::cargar(&rutas.config);

    let Some(_bloqueo) = adquirir_instancia_unica(&rutas)? else {
        tracing::info!("ya hay otra instancia en marcha; se abre el navegador");
        abrir_navegador(&config.url());
        return Ok(());
    };

    let db = Db::abrir(&rutas.bd)?;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("creando el runtime de tokio")?;

    let (tx_apagado, rx_apagado) = watch::channel(false);
    rt.block_on(async move {
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                tracing::info!("Ctrl+C recibido, cerrando");
                let _ = tx_apagado.send(true);
            }
        });
        servir(db, rutas, config, rx_apagado).await
    })?;
    tracing::info!("{NOMBRE_APP} cerrado");
    Ok(())
}

async fn servir(
    db: Db,
    rutas: Rutas,
    config: Config,
    mut apagado: watch::Receiver<bool>,
) -> Result<()> {
    let listener = web::escuchar(config.puerto).await?;
    let url = config.url();
    tracing::info!("escuchando en {url}");
    if config.abrir_navegador {
        abrir_navegador(&url);
    }
    let estado = Estado::nuevo(db, rutas, config, listener.local_addr()?.port());
    let señal = async move {
        let _ = apagado.wait_for(|v| *v).await;
    };
    web::servir_http(listener, estado, señal).await
}

/// Bloqueo exclusivo sobre `countia.lock`. Devuelve `None` si otra instancia ya lo tiene.
/// El bloqueo lo libera el sistema operativo al cerrar el proceso, aunque sea por un fallo.
fn adquirir_instancia_unica(rutas: &Rutas) -> Result<Option<File>> {
    let f = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&rutas.bloqueo)
        .with_context(|| format!("abriendo {}", rutas.bloqueo.display()))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e).context("bloqueando countia.lock"),
    }
}

pub fn abrir_navegador(url: &str) {
    if let Err(e) = webbrowser::open(url) {
        tracing::warn!("no se pudo abrir el navegador: {e}");
    }
}
