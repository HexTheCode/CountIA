//! Actualizaciones automáticas desde GitHub Releases.
//!
//! **Publicación** (`scripts/publicar.sh`): cada versión sube a su Release `CountIA.exe` y
//! `ultima.json`:
//!
//! ```json
//! { "version": "0.2.0", "sha256": "<hex del .exe>", "firma": "<hex ed25519>", "notas": "…" }
//! ```
//!
//! La firma ed25519 es sobre [`mensaje_firmado`] (versión + sha256), hecha con la clave privada
//! del autor (`scripts/generar-clave.sh`). La pública es [`CLAVE_PUBLICA`]. Firmar la versión
//! junto al hash impide que alguien sirva un `.exe` antiguo (pero firmado) como si fuera nuevo.
//!
//! **En la app**: se descarga `ultima.json` de la última Release; si la versión es mayor, la web
//! lo avisa. Al instalar: se descarga el `.exe` (la URL se construye aquí, no se toma del JSON),
//! se comprueban hash y firma, se hace una copia de la BD, se sustituye el `.exe` en marcha
//! (Windows deja renombrarlo aunque no borrarlo) y se relanza con `--tras-actualizar`.
//!
//! No se envía ningún dato del usuario: solo se descargan esos dos ficheros.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Clave pública ed25519 con la que se verifican las actualizaciones (hex).
pub const CLAVE_PUBLICA: &str = "7e25befa635de4fc26ee1f913b7319fba9dee32bea6522da18c8f87799806991";

/// Releases del repositorio. `COUNTIA_URL_ACTUALIZACIONES` permite otra base para probar con un
/// servidor local; es seguro porque la firma se comprueba igual.
const URL_RELEASES: &str = "https://github.com/HexTheCode/CountIA/releases";

const MAX_MANIFIESTO: u64 = 64 * 1024;
const MAX_EXE: u64 = 200 * 1024 * 1024;

/// Contenido de `ultima.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifiesto {
    pub version: String,
    pub sha256: String,
    pub firma: String,
    #[serde(default)]
    pub notas: String,
}

/// Situación de las actualizaciones mientras la app está abierta.
#[derive(Debug, Clone, Default)]
pub struct Situacion {
    /// Versión nueva encontrada en la última comprobación.
    pub disponible: Option<Manifiesto>,
    /// Fecha y hora de la última comprobación (para mostrarla).
    pub comprobado: Option<String>,
    /// Momento de la última comprobación (para la comprobación diaria).
    pub ultima: Option<std::time::Instant>,
    /// Error de la última comprobación o instalación, para el usuario.
    pub error: Option<String>,
    pub instalando: bool,
    /// Versión cuya firma no era válida: no se vuelve a ofrecer.
    pub rechazada: Option<String>,
}

/// La firma no corresponde a la clave de CountIA. No es un fallo pasajero (como una descarga
/// cortada): esa versión no se debe volver a ofrecer.
#[derive(Debug, thiserror::Error)]
#[error("la firma de la actualización no es válida; por seguridad no se instala")]
pub struct FirmaNoValida;

fn url_base() -> String {
    std::env::var("COUNTIA_URL_ACTUALIZACIONES")
        .unwrap_or_else(|_| URL_RELEASES.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn url_manifiesto() -> String {
    format!("{}/latest/download/ultima.json", url_base())
}

fn url_exe(version: &str) -> String {
    format!("{}/download/v{version}/CountIA.exe", url_base())
}

/// Texto exacto que se firma.
pub fn mensaje_firmado(version: &str, sha256: &str) -> String {
    format!(
        "countia-actualizacion\n{version}\n{}\n",
        sha256.to_ascii_lowercase()
    )
}

fn parsear_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut partes = v.trim().trim_start_matches('v').split('.');
    let mut siguiente = || partes.next()?.parse::<u64>().ok();
    let r = (siguiente()?, siguiente()?, siguiente()?);
    partes.next().is_none().then_some(r)
}

/// `true` si `candidata` es posterior a `actual` (versiones `x.y.z`).
pub fn es_mas_nueva(candidata: &str, actual: &str) -> bool {
    match (parsear_version(candidata), parsear_version(actual)) {
        (Some(c), Some(a)) => c > a,
        _ => false,
    }
}

/// Comprueba que `exe` es el del manifiesto y que el manifiesto está firmado con `clave`.
pub fn verificar(m: &Manifiesto, exe: &[u8], clave_hex: &str) -> Result<()> {
    if parsear_version(&m.version).is_none() {
        bail!("la actualización tiene un número de versión no válido");
    }
    let hash = hex::encode(Sha256::digest(exe));
    if !hash.eq_ignore_ascii_case(m.sha256.trim()) {
        bail!("el fichero descargado está incompleto o dañado; vuelve a intentarlo más tarde");
    }
    let clave = hex::decode(clave_hex).context("clave pública no válida")?;
    let firma = hex::decode(m.firma.trim()).unwrap_or_default();
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, clave)
        .verify(mensaje_firmado(&m.version, &hash).as_bytes(), &firma)
        .map_err(|_| FirmaNoValida.into())
}

fn agente(tiempo: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(tiempo))
        .timeout_connect(Some(Duration::from_secs(15)))
        .user_agent(format!("CountIA/{}", crate::VERSION))
        .build()
        .into()
}

fn sin_conexion(e: ureq::Error) -> anyhow::Error {
    tracing::warn!("actualizaciones: {e}");
    anyhow::anyhow!("no se ha podido conectar para buscar actualizaciones (¿hay internet?)")
}

/// Consulta la última versión publicada. `None` si no hay ninguna más nueva que `actual`.
pub fn buscar(actual: &str) -> Result<Option<Manifiesto>> {
    let url = url_manifiesto();
    let mut resp = match agente(Duration::from_secs(30)).get(&url).call() {
        Ok(r) => r,
        // Todavía no hay ninguna versión publicada.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(sin_conexion(e)),
    };
    let cuerpo = resp
        .body_mut()
        .with_config()
        .limit(MAX_MANIFIESTO)
        .read_to_vec()
        .map_err(sin_conexion)?;
    let m: Manifiesto = serde_json::from_slice(&cuerpo)
        .context("la información de la última versión no tiene el formato esperado")?;
    Ok(es_mas_nueva(&m.version, actual).then_some(m))
}

/// Descarga el `.exe` de la versión `m` y lo verifica.
pub fn descargar(m: &Manifiesto) -> Result<Vec<u8>> {
    let url = url_exe(&m.version);
    tracing::info!("descargando la actualización {} desde {url}", m.version);
    let mut resp = agente(Duration::from_secs(15 * 60))
        .get(&url)
        .call()
        .map_err(sin_conexion)?;
    let exe = resp
        .body_mut()
        .with_config()
        .limit(MAX_EXE)
        .read_to_vec()
        .map_err(sin_conexion)?;
    verificar(m, &exe, CLAVE_PUBLICA)?;
    tracing::info!("actualización {} descargada y verificada", m.version);
    Ok(exe)
}

fn con_sufijo(ruta: &Path, sufijo: &str) -> PathBuf {
    let mut nombre = ruta.file_name().unwrap_or_default().to_os_string();
    nombre.push(sufijo);
    ruta.with_file_name(nombre)
}

/// Sustituye el ejecutable `actual` (que puede estar en marcha) por `nuevo`.
///
/// Se escribe `<exe>.nuevo`, se renombra el actual a `<exe>.viejo` y el nuevo ocupa su sitio. Si
/// falla el último paso se deshace el primero. `<exe>.viejo` se borra al arrancar la versión
/// nueva ([`limpiar_restos`]).
pub fn sustituir_exe(actual: &Path, nuevo: &[u8]) -> Result<()> {
    let (temporal, viejo) = (con_sufijo(actual, ".nuevo"), con_sufijo(actual, ".viejo"));
    // Antes de escribir nada: si no existe el actual no hay nada que sustituir.
    let permisos = std::fs::metadata(actual)
        .with_context(|| format!("no se encuentra {}", actual.display()))?
        .permissions();
    std::fs::write(&temporal, nuevo)
        .with_context(|| format!("no se pudo escribir {}", temporal.display()))?;
    if let Err(e) = std::fs::set_permissions(&temporal, permisos) {
        let _ = std::fs::remove_file(&temporal);
        return Err(e).context("no se pudieron copiar los permisos del ejecutable");
    }
    let _ = std::fs::remove_file(&viejo);
    if let Err(e) = std::fs::rename(actual, &viejo) {
        let _ = std::fs::remove_file(&temporal);
        return Err(e).context("no se pudo apartar la versión actual de CountIA");
    }
    if let Err(e) = std::fs::rename(&temporal, actual) {
        let _ = std::fs::rename(&viejo, actual);
        let _ = std::fs::remove_file(&temporal);
        return Err(e).context("no se pudo colocar la versión nueva de CountIA");
    }
    Ok(())
}

/// Borra lo que haya quedado de una actualización anterior (al arrancar).
pub fn limpiar_restos(exe: &Path) {
    for sufijo in [".viejo", ".nuevo"] {
        let ruta = con_sufijo(exe, sufijo);
        if ruta.exists() {
            match std::fs::remove_file(&ruta) {
                Ok(()) => tracing::info!("borrado {}", ruta.display()),
                Err(e) => tracing::warn!("no se pudo borrar {}: {e}", ruta.display()),
            }
        }
    }
}

/// Arranca la versión nueva. Esperará a que esta termine (ver `--tras-actualizar`).
pub fn relanzar(exe: &Path) -> Result<()> {
    std::process::Command::new(exe)
        .arg("--tras-actualizar")
        .spawn()
        .context("no se pudo arrancar la versión nueva")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn par_de_prueba() -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap()
    }

    fn firmado(par: &Ed25519KeyPair, version: &str, exe: &[u8]) -> Manifiesto {
        let sha256 = hex::encode(Sha256::digest(exe));
        let firma = hex::encode(par.sign(mensaje_firmado(version, &sha256).as_bytes()));
        Manifiesto {
            version: version.into(),
            sha256,
            firma,
            notas: String::new(),
        }
    }

    #[test]
    fn versiones() {
        assert!(es_mas_nueva("0.2.0", "0.1.0"));
        assert!(es_mas_nueva("v0.10.0", "0.9.9"));
        assert!(es_mas_nueva("1.0.0", "0.99.99"));
        assert!(!es_mas_nueva("0.1.0", "0.1.0"));
        assert!(!es_mas_nueva("0.0.9", "0.1.0"));
        assert!(!es_mas_nueva("0.2", "0.1.0"));
        assert!(!es_mas_nueva("0.2.0-beta", "0.1.0"));
        assert!(!es_mas_nueva("basura", "0.1.0"));
    }

    #[test]
    fn verificacion_de_firma_y_hash() {
        let par = par_de_prueba();
        let clave = hex::encode(par.public_key().as_ref());
        let exe = b"MZ ejecutable de prueba".to_vec();
        let m = firmado(&par, "0.2.0", &exe);
        verificar(&m, &exe, &clave).unwrap();

        // Fichero alterado.
        let e = verificar(&m, b"MZ otro", &clave).unwrap_err();
        assert!(e.to_string().contains("dañado"), "{e}");
        assert!(
            !e.is::<FirmaNoValida>(),
            "una descarga dañada se puede reintentar"
        );

        // Versión cambiada (p. ej. hacer pasar un .exe antiguo por uno nuevo).
        let mut otra_version = m.clone();
        otra_version.version = "9.9.9".into();
        let e = verificar(&otra_version, &exe, &clave).unwrap_err();
        assert!(e.is::<FirmaNoValida>(), "{e}");

        // Firmado con otra clave.
        let otro_par = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let ajeno = firmado(&otro_par, "0.2.0", &exe);
        assert!(verificar(&ajeno, &exe, &clave).is_err());

        // Firma vacía o con basura.
        let mut sin_firma = m.clone();
        sin_firma.firma = "zz".into();
        assert!(verificar(&sin_firma, &exe, &clave).is_err());
    }

    #[test]
    fn clave_publica_valida() {
        assert_eq!(hex::decode(CLAVE_PUBLICA).unwrap().len(), 32);
    }

    #[test]
    fn sustituir_y_limpiar() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("CountIA.exe");
        std::fs::write(&exe, b"version 1").unwrap();

        sustituir_exe(&exe, b"version 2").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"version 2");
        let viejo = con_sufijo(&exe, ".viejo");
        assert_eq!(std::fs::read(&viejo).unwrap(), b"version 1");

        // Una segunda actualización sustituye también el .viejo anterior.
        sustituir_exe(&exe, b"version 3").unwrap();
        assert_eq!(std::fs::read(&viejo).unwrap(), b"version 2");

        limpiar_restos(&exe);
        assert!(!viejo.exists());
        assert_eq!(std::fs::read(&exe).unwrap(), b"version 3");
    }

    #[test]
    fn sustituir_sin_exe_actual_falla_sin_dejar_restos() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("no-existe.exe");
        assert!(sustituir_exe(&exe, b"nuevo").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
