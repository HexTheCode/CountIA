//! Icono en la bandeja del sistema de Windows (junto al reloj), solo en modo navegador.
//!
//! Windows exige que el icono viva en un hilo con bucle de mensajes, así que el hilo principal
//! queda para la bandeja y el servidor web corre en otro hilo con el runtime de tokio.
//!
//! - Clic en el icono o «Abrir CountIA»: abre la web en el navegador.
//! - «Abrir la carpeta de datos»: abre el Explorador en la carpeta de datos.
//! - «Salir»: apaga el servidor de forma ordenada y cierra el programa.

use anyhow::{Context, Result, anyhow};
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

const ABRIR: &str = "abrir";
const CARPETA: &str = "carpeta";
const SALIR: &str = "salir";
/// Recurso del icono del programa en el `.exe` (el que pone `tauri-build`, ver `build.rs`).
const ICONO_RECURSO: u16 = 32512;

/// Ejecuta `servidor` en otro hilo y muestra el icono hasta que el usuario pulsa «Salir» o el
/// servidor termina. Devuelve el resultado del servidor.
pub fn ejecutar(
    rt: Runtime,
    url: String,
    carpeta_datos: PathBuf,
    apagado: Arc<watch::Sender<bool>>,
    servidor: impl Future<Output = Result<()>> + Send + 'static,
) -> Result<()> {
    let hilo = std::thread::Builder::new()
        .name("servidor".into())
        .spawn(move || {
            let r = rt.block_on(servidor);
            rt.shutdown_timeout(Duration::from_secs(5));
            r
        })
        .context("no se pudo arrancar el hilo del servidor")?;

    let icono = match crear_icono(&url) {
        Ok(i) => Some(i),
        Err(e) => {
            // Sin icono el programa sigue funcionando; solo falta el acceso rápido.
            tracing::error!("no se pudo crear el icono de la bandeja: {e:#}");
            None
        }
    };

    let mut salir = false;
    while !salir && !hilo.is_finished() {
        bombear_mensajes(Duration::from_millis(200));
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            match ev.id.0.as_str() {
                ABRIR => crate::app::abrir_navegador(&url),
                CARPETA => abrir_carpeta(&carpeta_datos),
                SALIR => salir = true,
                _ => {}
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                crate::app::abrir_navegador(&url);
            }
        }
    }
    if salir {
        tracing::info!("«Salir» pulsado en la bandeja, cerrando");
    }

    // El icono desaparece en cuanto se pulsa «Salir», aunque el servidor tarde un poco en parar.
    drop(icono);
    let _ = apagado.send(true);
    hilo.join()
        .map_err(|_| anyhow!("el servidor se detuvo por un error interno"))?
}

fn crear_icono(url: &str) -> Result<tray_icon::TrayIcon> {
    let menu = Menu::new();
    menu.append_items(&[
        &MenuItem::with_id(ABRIR, "Abrir CountIA", true, None),
        &MenuItem::with_id(CARPETA, "Abrir la carpeta de datos", true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id(SALIR, "Salir", true, None),
    ])?;
    let icono =
        Icon::from_resource(ICONO_RECURSO, None).context("cargando el icono del programa")?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(format!("CountIA — {url}"))
        .with_icon(icono)
        .build()
        .context("creando el icono de la bandeja")
}

/// Atiende los mensajes de Windows pendientes, esperando como mucho `espera` a que llegue alguno.
fn bombear_mensajes(espera: Duration) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
        TranslateMessage,
    };
    // SAFETY: llamadas Win32 estándar sobre un `MSG` local; sin objetos que esperar (0, null).
    unsafe {
        MsgWaitForMultipleObjects(
            0,
            std::ptr::null(),
            0,
            espera.as_millis() as u32,
            QS_ALLINPUT,
        );
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn abrir_carpeta(carpeta: &std::path::Path) {
    if let Err(e) = std::process::Command::new("explorer.exe")
        .arg(carpeta)
        .spawn()
    {
        tracing::warn!("no se pudo abrir la carpeta de datos: {e}");
    }
}
