//! Implementación para Windows: instalación, arranque automático y avisos.

use super::{Desinstalacion, EstadoInstalacion, misma_ruta, orden_arranque, ruta_instalacion};
use crate::NOMBRE_APP;
use anyhow::{Context, Result};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};

/// Clave del registro con los programas que arrancan al iniciar sesión el usuario.
const CLAVE_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NOMBRE_ACCESO: &str = "CountIA.lnk";

/// Dónde se instala cada cosa. Separado para poder probarlo con carpetas y claves temporales.
struct Destinos {
    exe: PathBuf,
    accesos: Vec<PathBuf>,
    clave_run: String,
}

impl Destinos {
    fn del_usuario() -> Result<Self> {
        let base =
            directories::BaseDirs::new().context("no se pudo localizar la carpeta del usuario")?;
        let mut accesos = vec![
            base.data_dir()
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(NOMBRE_ACCESO),
        ];
        // `UserDirs` usa la ruta real del escritorio aunque esté redirigido (p. ej. a OneDrive).
        if let Some(escritorio) = directories::UserDirs::new()
            .as_ref()
            .and_then(|u| u.desktop_dir())
        {
            accesos.push(escritorio.join(NOMBRE_ACCESO));
        }
        Ok(Self {
            exe: ruta_instalacion(base.data_local_dir()),
            accesos,
            clave_run: CLAVE_RUN.to_string(),
        })
    }
}

fn exe_actual() -> Result<PathBuf> {
    std::env::current_exe().context("no se pudo saber dónde está CountIA.exe")
}

pub fn estado() -> Result<EstadoInstalacion> {
    let d = Destinos::del_usuario()?;
    Ok(EstadoInstalacion {
        autoarranque: leer_run(&d.clave_run).is_some(),
        instalada: misma_ruta(&exe_actual()?, &d.exe),
    })
}

pub fn instalar() -> Result<PathBuf> {
    let d = Destinos::del_usuario()?;
    instalar_en(&d, &exe_actual()?)?;
    Ok(d.exe)
}

pub fn quitar_autoarranque() -> Result<()> {
    borrar_run(&Destinos::del_usuario()?.clave_run)
}

pub fn desinstalar() -> Result<Desinstalacion> {
    desinstalar_en(&Destinos::del_usuario()?, &exe_actual()?)
}

fn instalar_en(d: &Destinos, actual: &Path) -> Result<()> {
    if !misma_ruta(actual, &d.exe) {
        copiar_exe(actual, &d.exe)?;
        tracing::info!("CountIA instalado en {}", d.exe.display());
    }
    // Un acceso directo que no se pueda crear no impide el resto de la instalación.
    for acceso in &d.accesos {
        if let Err(e) = crear_acceso(&d.exe, acceso) {
            tracing::warn!(
                "no se pudo crear el acceso directo {}: {e:#}",
                acceso.display()
            );
        }
    }
    let (clave, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(&d.clave_run)
        .context("no se pudo abrir el registro de Windows")?;
    clave
        .set_value(NOMBRE_APP, &orden_arranque(&d.exe))
        .context("no se pudo activar el arranque automático en el registro")?;
    tracing::info!("arranque automático activado");
    Ok(())
}

/// Copia a un fichero temporal y lo renombra al final, para no dejar nunca un `.exe` a medias.
fn copiar_exe(origen: &Path, destino: &Path) -> Result<()> {
    let carpeta = destino
        .parent()
        .context("ruta de instalación sin carpeta")?;
    std::fs::create_dir_all(carpeta)
        .with_context(|| format!("no se pudo crear la carpeta {}", carpeta.display()))?;
    let temporal = destino.with_extension("exe.nuevo");
    std::fs::copy(origen, &temporal)
        .with_context(|| format!("no se pudo copiar CountIA a {}", carpeta.display()))?;
    if let Err(e) = std::fs::rename(&temporal, destino) {
        let _ = std::fs::remove_file(&temporal);
        return Err(e).context(
            "No se pudo sustituir el CountIA instalado. Si hay otro CountIA abierto, ciérralo \
             (icono junto al reloj → Salir) y vuelve a intentarlo",
        );
    }
    Ok(())
}

fn crear_acceso(exe: &Path, acceso: &Path) -> Result<()> {
    if let Some(carpeta) = acceso.parent() {
        std::fs::create_dir_all(carpeta)?;
    }
    let mut lnk = mslnk::ShellLink::new(exe)?;
    lnk.set_name(Some("Contabilidad local".to_string()));
    lnk.set_working_dir(exe.parent().map(|p| p.display().to_string()));
    lnk.set_icon_location(Some(exe.display().to_string()));
    lnk.create_lnk(acceso)?;
    Ok(())
}

fn desinstalar_en(d: &Destinos, actual: &Path) -> Result<Desinstalacion> {
    borrar_run(&d.clave_run)?;
    for acceso in &d.accesos {
        borrar_si_existe(acceso)?;
    }
    let carpeta = d.exe.parent().unwrap_or(&d.exe).to_path_buf();
    // Windows no deja borrar un `.exe` en marcha.
    let programa_borrado = !misma_ruta(actual, &d.exe);
    if programa_borrado {
        borrar_si_existe(&d.exe)?;
        let _ = std::fs::remove_dir(&carpeta); // solo si ha quedado vacía
    }
    tracing::info!("CountIA desinstalado (programa borrado: {programa_borrado})");
    Ok(Desinstalacion {
        carpeta,
        programa_borrado,
    })
}

fn borrar_si_existe(ruta: &Path) -> Result<()> {
    match std::fs::remove_file(ruta) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).with_context(|| format!("no se pudo borrar {}", ruta.display()))
        }
        _ => Ok(()),
    }
}

fn leer_run(clave_run: &str) -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(clave_run, KEY_READ)
        .ok()?
        .get_value(NOMBRE_APP)
        .ok()
}

fn borrar_run(clave_run: &str) -> Result<()> {
    let clave =
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(clave_run, KEY_SET_VALUE) {
            Ok(c) => c,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e).context("no se pudo abrir el registro de Windows"),
        };
    match clave.delete_value(NOMBRE_APP) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).context("no se pudo quitar el arranque automático del registro")
        }
        _ => {
            tracing::info!("arranque automático desactivado");
            Ok(())
        }
    }
}

/// Ventana de aviso modal. Bloquea hasta que el usuario pulsa «Aceptar».
pub fn mensaje(texto: &str, es_error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    let utf16 = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (texto, titulo) = (utf16(texto), utf16(NOMBRE_APP));
    let icono = if es_error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    // SAFETY: las dos cadenas son UTF-16 terminadas en 0 y viven hasta el final de la llamada.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            texto.as_ptr(),
            titulo.as_ptr(),
            MB_OK | icono | MB_SETFOREGROUND,
        );
    }
}

#[cfg(test)]
mod tests {
    //! Se ejecutan con wine: `cargo test --target x86_64-pc-windows-gnu`.
    use super::*;

    #[test]
    fn instalar_y_desinstalar() {
        let dir = tempfile::tempdir().unwrap();
        let origen = dir.path().join("Descargas").join("countia.exe");
        std::fs::create_dir_all(origen.parent().unwrap()).unwrap();
        std::fs::write(&origen, b"version 1").unwrap();
        let d = Destinos {
            exe: ruta_instalacion(&dir.path().join("Local")),
            accesos: vec![dir.path().join("Escritorio").join(NOMBRE_ACCESO)],
            clave_run: r"Software\CountIA-pruebas\Run".to_string(),
        };
        let _ = borrar_run(&d.clave_run);

        instalar_en(&d, &origen).unwrap();
        assert_eq!(std::fs::read(&d.exe).unwrap(), b"version 1");
        assert!(d.accesos[0].exists());
        assert_eq!(leer_run(&d.clave_run), Some(orden_arranque(&d.exe)));

        // Reinstalar desde una versión nueva sustituye el programa.
        std::fs::write(&origen, b"version 2").unwrap();
        instalar_en(&d, &origen).unwrap();
        assert_eq!(std::fs::read(&d.exe).unwrap(), b"version 2");

        // Desde la copia instalada no se copia nada (se copiaría sobre sí misma).
        instalar_en(&d, &d.exe).unwrap();

        // La copia instalada en marcha no se puede borrar.
        let r = desinstalar_en(&d, &d.exe).unwrap();
        assert!(!r.programa_borrado);
        assert!(d.exe.exists());
        assert_eq!(leer_run(&d.clave_run), None);
        assert!(!d.accesos[0].exists());

        instalar_en(&d, &origen).unwrap();
        let r = desinstalar_en(&d, &origen).unwrap();
        assert!(r.programa_borrado);
        assert!(!d.exe.exists());
        assert!(!r.carpeta.exists());

        // Desinstalar dos veces no falla.
        desinstalar_en(&d, &origen).unwrap();
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(r"Software\CountIA-pruebas");
    }
}
