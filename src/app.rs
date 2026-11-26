//! Arranque de la aplicación: línea de comandos, instancia única, BD y servidor.

use crate::config::Config;
use crate::db::Db;
use crate::paths::Rutas;
use crate::web::{self, Estado};
use crate::{NOMBRE_APP, VERSION, copias, logging, plataforma};
use anyhow::{Context, Result, bail};
use std::fs::File;
use tokio::sync::watch;

const AYUDA: &str = "\
CountIA — contabilidad local

Uso:
  countia               Arranca la aplicación
  countia --install     Instala CountIA en este usuario de Windows: lo copia a
                        %LOCALAPPDATA%\\Programs\\CountIA, crea accesos directos en el menú
                        Inicio y el escritorio y lo arranca al encender el ordenador
  countia --uninstall   Quita el arranque automático, los accesos directos y el programa
                        instalado (los datos no se borran)
  countia --version     Muestra la versión
";

/// Punto de entrada. `args` no incluye el nombre del programa.
pub fn ejecutar(args: Vec<String>) -> Result<()> {
    match args.first().map(String::as_str) {
        None => arrancar().context("CountIA no ha podido arrancar"),
        Some("--install") => instalar(),
        Some("--uninstall") => desinstalar(),
        Some("--version" | "-V") => {
            plataforma::mensaje(&format!("{NOMBRE_APP} {VERSION}"), false);
            Ok(())
        }
        Some("--help" | "-h") => {
            plataforma::mensaje(AYUDA, false);
            Ok(())
        }
        Some(otro) => bail!("Opción desconocida: {otro}\n\n{AYUDA}"),
    }
}

fn instalar() -> Result<()> {
    let exe = plataforma::instalar()?;
    plataforma::mensaje(
        &format!(
            "CountIA se ha instalado en:\n{}\n\n\
             Tienes un acceso directo en el escritorio y en el menú Inicio, \
             y CountIA se abrirá solo cada vez que enciendas el ordenador.",
            exe.display()
        ),
        false,
    );
    Ok(())
}

fn desinstalar() -> Result<()> {
    let d = plataforma::desinstalar()?;
    let mut texto = String::from(
        "CountIA ya no se abrirá al encender el ordenador y se han quitado los accesos directos.",
    );
    if !d.programa_borrado {
        texto.push_str(&format!(
            "\n\nPara terminar, cierra CountIA (icono junto al reloj → Salir) y borra la carpeta:\n{}",
            d.carpeta.display()
        ));
    }
    texto.push_str("\n\nTus datos no se han borrado.");
    plataforma::mensaje(&texto, false);
    Ok(())
}

fn arrancar() -> Result<()> {
    let rutas = Rutas::detectar()?;
    rutas.crear_carpetas()?;
    let _guard_logs = logging::iniciar(&rutas.logs)?;
    tracing::info!(
        "arrancando {NOMBRE_APP} {VERSION}; datos en {}",
        rutas.datos.display()
    );
    // El error se registra aquí: al salir de esta función se cierra el fichero de logs.
    let r = arrancar_con_logs(rutas);
    if let Err(e) = &r {
        tracing::error!("{e:#}");
    }
    r
}

fn arrancar_con_logs(rutas: Rutas) -> Result<()> {
    let config = Config::cargar(&rutas.config);

    let Some(_bloqueo) = adquirir_instancia_unica(&rutas)? else {
        tracing::info!("ya hay otra instancia en marcha; se abre el navegador");
        abrir_navegador(&config.url());
        return Ok(());
    };

    // Copia del día antes de abrir la BD (y antes de aplicar migraciones nuevas).
    if rutas.bd.exists() {
        match rusqlite::Connection::open(&rutas.bd)
            .map_err(anyhow::Error::from)
            .and_then(|c| copias::copia_diaria(&c, &rutas.copias))
        {
            Ok(_) => {}
            Err(e) => tracing::error!("no se pudo hacer la copia de seguridad diaria: {e:#}"),
        }
    }

    let db = Db::abrir(&rutas.bd)?;

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("creando el runtime de tokio")?;

    // El puerto se abre aquí para que un puerto ocupado se avise antes de mostrar la bandeja.
    let listener = rt.block_on(web::escuchar(config.puerto))?;
    let (tx_apagado, rx_apagado) = watch::channel(false);

    #[cfg(windows)]
    {
        let (url, carpeta) = (config.url(), rutas.datos.clone());
        let servidor = servir(listener, db, rutas, config, rx_apagado);
        crate::bandeja::ejecutar(rt, url, carpeta, tx_apagado, servidor)?;
    }
    #[cfg(not(windows))]
    rt.block_on(async move {
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                tracing::info!("Ctrl+C recibido, cerrando");
                let _ = tx_apagado.send(true);
            }
        });
        servir(listener, db, rutas, config, rx_apagado).await
    })?;

    tracing::info!("{NOMBRE_APP} cerrado");
    Ok(())
}

async fn servir(
    listener: tokio::net::TcpListener,
    db: Db,
    rutas: Rutas,
    config: Config,
    mut apagado: watch::Receiver<bool>,
) -> Result<()> {
    let url = config.url();
    tracing::info!("escuchando en {url}");
    if config.abrir_navegador {
        abrir_navegador(&url);
    }
    let https = config.https;
    let estado = Estado::nuevo(
        db.clone(),
        rutas.clone(),
        config,
        listener.local_addr()?.port(),
    );

    // Si la aplicación sigue abierta al cambiar de día, también se hace la copia diaria.
    tokio::spawn(async move {
        let mut cada_hora = tokio::time::interval(std::time::Duration::from_secs(3600));
        cada_hora.tick().await;
        loop {
            cada_hora.tick().await;
            let dir = rutas.copias.clone();
            if let Err(e) = db.con(move |c| copias::copia_diaria(c, &dir)).await {
                tracing::error!("copia de seguridad diaria: {e:#}");
            }
        }
    });

    let señal = async move {
        let _ = apagado.wait_for(|v| *v).await;
    };
    if https {
        web::tls::servir_https(listener, estado, señal).await
    } else {
        web::servir_http(listener, estado, señal).await
    }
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
