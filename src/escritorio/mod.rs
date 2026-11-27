//! Aplicación de escritorio: CountIA en su propia ventana (Tauri 2) en lugar de una pestaña del
//! navegador (ver `docs/plan-tauri.md`).
//!
//! La ventana carga `countia://localhost/` y el [`protocolo`] pasa cada petición al router de axum
//! en memoria, sin abrir ningún puerto. El JavaScript no llama a nada de Tauri: la ventana no tiene
//! permisos (`capabilities/default.json`).
//!
//! - Cerrar la ventana cierra CountIA (salvo que haya una actualización o una importación a medias,
//!   en cuyo caso se pregunta).
//! - Abrir CountIA otra vez trae la ventana al frente (`tauri-plugin-single-instance`).
//! - Enviar `true` por el canal de apagado del [`Estado`] (al instalar una actualización, o con
//!   Ctrl+C) cierra la ventana.

pub mod protocolo;

use crate::web::{self, Estado};
use anyhow::{Context, Result, anyhow};
use axum::Router;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tokio::runtime::Runtime;

/// Etiqueta de la ventana principal (la única).
const VENTANA: &str = "principal";
/// Tamaño inicial y mínimo de la ventana, en píxeles lógicos.
const TAMAÑO: (f64, f64) = (1280.0, 860.0);
const TAMAÑO_MINIMO: (f64, f64) = (1024.0, 700.0);

/// Página de Microsoft para instalar el runtime de WebView2 (el que usa la ventana en Windows).
pub const DESCARGA_WEBVIEW2: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

/// Aplicación de Tauri preparada, con la ventana aún sin crear.
pub struct Escritorio {
    app: tauri::App,
}

/// Cómo ha terminado [`Escritorio::ejecutar`].
pub enum Fin {
    /// El usuario ha cerrado la ventana o se ha pedido el apagado.
    Cerrada,
    /// No se ha podido crear la ventana: hay que seguir en modo navegador.
    SinVentana(anyhow::Error),
}

/// Lo que necesita el protocolo propio para atender las peticiones de la ventana.
struct Puente {
    router: Router,
    rt: tokio::runtime::Handle,
}

/// Prepara la aplicación de Tauri. Se llama antes de abrir la base de datos.
///
/// **Si ya hay otra CountIA con ventana, le pide que se ponga al frente y termina este proceso**
/// (lo hace `tauri-plugin-single-instance` dentro de `build`).
///
/// Devuelve un error si este ordenador no puede mostrar la ventana (sin WebView2 en Windows, sin
/// pantalla gráfica en Linux): entonces se usa el modo navegador.
pub fn preparar() -> Result<Escritorio> {
    comprobar_requisitos()?;
    tracing::debug!("preparando la ventana (si ya hay otra CountIA con ventana, se cierra esta)");
    let app = tauri::Builder::default()
        // El primero, para que una segunda instancia termine antes de inicializar nada más.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tracing::info!("se ha vuelto a abrir CountIA: se trae la ventana al frente");
            traer_al_frente(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(
            protocolo::ESQUEMA,
            |ctx, peticion, respuesta| {
                let Some(puente) = ctx.app_handle().try_state::<Puente>() else {
                    respuesta.respond(protocolo::no_disponible());
                    return;
                };
                let router = puente.router.clone();
                puente.rt.spawn(async move {
                    respuesta.respond(protocolo::atender(router, peticion).await);
                });
            },
        )
        .build(tauri::generate_context!())
        .context("no se pudo preparar la ventana")?;
    Ok(Escritorio { app })
}

fn comprobar_requisitos() -> Result<()> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        anyhow::bail!("no hay pantalla gráfica (ni DISPLAY ni WAYLAND_DISPLAY)");
    }
    let version = tauri::webview_version()
        .map_err(|e| anyhow!("no está instalado el componente para mostrar la ventana: {e}"))?;
    tracing::info!("componente de la ventana: versión {version}");
    Ok(())
}

impl Escritorio {
    /// Abre la ventana y atiende sus peticiones con `estado` hasta que se cierra. Ocupa el hilo
    /// principal; el trabajo (base de datos, actualizaciones…) va en el runtime `rt`.
    pub fn ejecutar(self, rt: &Runtime, estado: Estado) -> Fin {
        let app = self.app;
        app.manage(Puente {
            router: web::router_interno(estado.clone()),
            rt: rt.handle().clone(),
        });

        // Apagado pedido desde dentro (al instalar una actualización, Ctrl+C): se cierra la ventana.
        let handle = app.handle().clone();
        let mut rx_apagado = estado.apagado.subscribe();
        let vigilante = rt.spawn(async move {
            if rx_apagado.wait_for(|v| *v).await.is_ok() {
                tracing::info!("apagado pedido: se cierra la ventana");
                handle.exit(0);
            }
        });

        let fallo = Rc::new(RefCell::new(None));
        let fallo_ventana = fallo.clone();
        let preguntando = Arc::new(AtomicBool::new(false));
        let apagado = estado.apagado.clone();
        app.run_return(move |app, evento| match evento {
            RunEvent::Ready => {
                if let Err(e) = crear_ventana(app) {
                    *fallo_ventana.borrow_mut() = Some(e);
                    app.exit(1);
                }
            }
            RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if label == VENTANA => {
                if let Some(motivo) = motivo_para_no_cerrar(&estado) {
                    api.prevent_close();
                    if !preguntando.swap(true, Ordering::SeqCst) {
                        preguntar_antes_de_cerrar(app, &estado, motivo, preguntando.clone());
                    }
                }
            }
            RunEvent::Exit => tracing::info!("ventana cerrada"),
            _ => {}
        });

        vigilante.abort();
        match fallo.take() {
            // Sin apagar: CountIA sigue en modo navegador con el mismo estado.
            Some(e) => Fin::SinVentana(e),
            None => {
                let _ = apagado.send(true);
                Fin::Cerrada
            }
        }
    }
}

fn crear_ventana(app: &AppHandle) -> Result<()> {
    let url = protocolo::URL_INICIO
        .parse()
        .context("dirección de la ventana no válida")?;
    let ventana = WebviewWindowBuilder::new(app, VENTANA, WebviewUrl::CustomProtocol(url))
        .title(crate::NOMBRE_APP)
        .inner_size(TAMAÑO.0, TAMAÑO.1)
        .min_inner_size(TAMAÑO_MINIMO.0, TAMAÑO_MINIMO.1)
        .center()
        // Se muestra cuando ya tiene su tamaño definitivo.
        .visible(false)
        // Sin esto, Tauri se queda los ficheros arrastrados y no llegan a «Importar extracto».
        .disable_drag_drop_handler()
        .build()
        .context("no se pudo crear la ventana")?;
    if no_cabe(&ventana) {
        let _ = ventana.maximize();
    }
    ventana.show().context("no se pudo mostrar la ventana")?;
    let _ = ventana.set_focus();
    Ok(())
}

/// La ventana no cabe en la pantalla (portátiles de 1366×768): mejor maximizada.
fn no_cabe(ventana: &WebviewWindow) -> bool {
    let (Ok(tamaño), Ok(Some(pantalla))) = (ventana.outer_size(), ventana.current_monitor())
    else {
        return false;
    };
    let zona = pantalla.work_area().size;
    tamaño.width > zona.width || tamaño.height > zona.height
}

fn traer_al_frente(app: &AppHandle) {
    if let Some(v) = app.get_webview_window(VENTANA) {
        let _ = v.unminimize();
        let _ = v.show();
        let _ = v.set_focus();
    }
}

enum Motivo {
    Actualizando,
    ImportacionSinGuardar(String),
}

fn motivo_para_no_cerrar(estado: &Estado) -> Option<Motivo> {
    let instalando = estado
        .actualizacion
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .instalando;
    if instalando {
        return Some(Motivo::Actualizando);
    }
    web::api::importar::sin_guardar(estado).map(Motivo::ImportacionSinGuardar)
}

/// Diálogo al intentar cerrar con algo a medias. `preguntando` evita abrir otro si se vuelve a
/// pulsar la X mientras está a la vista.
fn preguntar_antes_de_cerrar(
    app: &AppHandle,
    estado: &Estado,
    motivo: Motivo,
    preguntando: Arc<AtomicBool>,
) {
    let (texto, kind, botones) = match &motivo {
        Motivo::Actualizando => (
            "CountIA se está actualizando.\n\n\
             Se cerrará y se volverá a abrir solo dentro de unos segundos."
                .to_string(),
            MessageDialogKind::Info,
            MessageDialogButtons::OkCustom("Entendido".into()),
        ),
        Motivo::ImportacionSinGuardar(fichero) => (
            format!(
                "El extracto «{fichero}» está en vista previa, pero todavía no se ha guardado.\n\n\
                 Si cierras CountIA ahora, sus movimientos no se importarán."
            ),
            MessageDialogKind::Warning,
            MessageDialogButtons::OkCancelCustom(
                "Cerrar sin importar".into(),
                "Volver a CountIA".into(),
            ),
        ),
    };
    let mut dialogo = app
        .dialog()
        .message(texto)
        .title(crate::NOMBRE_APP)
        .kind(kind)
        .buttons(botones);
    if let Some(v) = app.get_webview_window(VENTANA) {
        dialogo = dialogo.parent(&v);
    }
    let (app, estado) = (app.clone(), estado.clone());
    dialogo.show(move |aceptado| {
        preguntando.store(false, Ordering::SeqCst);
        if aceptado && matches!(motivo, Motivo::ImportacionSinGuardar(_)) {
            tracing::info!("se cierra con una importación sin guardar");
            estado
                .pendientes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            if let Some(v) = app.get_webview_window(VENTANA) {
                let _ = v.destroy();
            }
        }
    });
}
