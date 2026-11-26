//! Copias de seguridad de la base de datos.
//!
//! - Una copia diaria `copias/countia-AAAA-MM-DD.db` al arrancar (y cada hora se comprueba si ya
//!   existe la del día, por si la aplicación lleva varios días abierta). Se conservan las
//!   últimas [`CONSERVAR`].
//! - "Exportar copia" genera una copia en ese momento para descargarla.
//!
//! Se usa `VACUUM INTO`, que produce una copia consistente aunque la BD esté abierta.

use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONSERVAR: usize = 30;

fn nombre_diario(fecha: NaiveDate) -> String {
    format!("countia-{}.db", fecha.format("%Y-%m-%d"))
}

/// `countia-AAAA-MM-DD.db`
fn es_copia_diaria(nombre: &str) -> bool {
    nombre
        .strip_prefix("countia-")
        .and_then(|r| r.strip_suffix(".db"))
        .is_some_and(|f| NaiveDate::parse_from_str(f, "%Y-%m-%d").is_ok())
}

/// Hace la copia del día si todavía no existe. Devuelve la ruta si se ha creado.
pub fn copia_diaria(conn: &Connection, dir: &Path) -> Result<Option<PathBuf>> {
    fs::create_dir_all(dir)?;
    let destino = dir.join(nombre_diario(Local::now().date_naive()));
    if destino.exists() {
        return Ok(None);
    }
    volcar(conn, &destino)?;
    purgar(dir, CONSERVAR)?;
    tracing::info!("copia de seguridad creada: {}", destino.display());
    Ok(Some(destino))
}

/// Copia consistente de la BD en `destino` (que no debe existir).
pub fn volcar(conn: &Connection, destino: &Path) -> Result<()> {
    let ruta = destino
        .to_str()
        .context("la ruta de la copia no es texto válido")?;
    // Se escribe en un temporal y se renombra: nunca queda una copia a medias con el nombre final.
    let temporal = destino.with_extension("db.tmp");
    let _ = fs::remove_file(&temporal);
    conn.execute(
        "VACUUM INTO ?1",
        [temporal.to_str().context("ruta temporal no válida")?],
    )
    .with_context(|| format!("creando la copia {ruta}"))?;
    fs::rename(&temporal, destino).with_context(|| format!("renombrando la copia a {ruta}"))?;
    Ok(())
}

/// Borra las copias diarias más antiguas y deja `conservar`.
pub fn purgar(dir: &Path, conservar: usize) -> Result<usize> {
    let mut copias: Vec<String> = fs::read_dir(dir)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| es_copia_diaria(n))
        .collect();
    copias.sort();
    let sobran = copias.len().saturating_sub(conservar);
    for n in &copias[..sobran] {
        fs::remove_file(dir.join(n))?;
    }
    Ok(sobran)
}

/// Genera una copia en este momento y devuelve sus bytes (para descargarla).
pub fn exportar(conn: &Connection, dir: &Path) -> Result<Vec<u8>> {
    fs::create_dir_all(dir)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let destino = dir.join(format!("exportacion-{nanos}.db"));
    volcar(conn, &destino)?;
    let datos = fs::read(&destino);
    let _ = fs::remove_file(&destino);
    Ok(datos?)
}

#[derive(Debug, Clone, Serialize)]
pub struct Copia {
    pub nombre: String,
    pub bytes: u64,
    /// Fecha de modificación, `AAAA-MM-DD HH:MM`.
    pub fecha: String,
}

/// Copias diarias, de la más reciente a la más antigua.
pub fn listar(dir: &Path) -> Result<Vec<Copia>> {
    let mut v = Vec::new();
    let Ok(entradas) = fs::read_dir(dir) else {
        return Ok(v);
    };
    for e in entradas.flatten() {
        let Ok(nombre) = e.file_name().into_string() else {
            continue;
        };
        if !es_copia_diaria(&nombre) {
            continue;
        }
        let meta = e.metadata()?;
        let fecha = meta
            .modified()
            .map(|m| {
                DateTime::<Local>::from(m)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        v.push(Copia {
            nombre,
            bytes: meta.len(),
            fecha,
        });
    }
    v.sort_by(|a, b| b.nombre.cmp(&a.nombre));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copia_diaria_una_vez_y_purga() {
        let dir = tempfile::tempdir().unwrap();
        let bd = dir.path().join("countia.db");
        let conn = Connection::open(&bd).unwrap();
        conn.execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (42);")
            .unwrap();
        let copias = dir.path().join("copias");
        fs::create_dir_all(&copias).unwrap();
        for d in 1..=31 {
            fs::write(copias.join(format!("countia-2020-01-{d:02}.db")), "x").unwrap();
        }
        fs::write(copias.join("otra-cosa.db"), "x").unwrap();

        let creada = copia_diaria(&conn, &copias).unwrap().unwrap();
        assert!(copia_diaria(&conn, &copias).unwrap().is_none());

        let restaurada = Connection::open(&creada).unwrap();
        let x: i64 = restaurada
            .query_row("SELECT x FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(x, 42);

        let lista = listar(&copias).unwrap();
        assert_eq!(lista.len(), CONSERVAR);
        assert_eq!(
            lista[0].nombre,
            creada.file_name().unwrap().to_str().unwrap()
        );
        assert!(copias.join("otra-cosa.db").exists());
        assert!(!copias.join("countia-2020-01-02.db").exists());

        let bytes = exportar(&conn, &copias).unwrap();
        assert!(bytes.starts_with(b"SQLite format 3\0"));
        assert_eq!(listar(&copias).unwrap().len(), CONSERVAR);
    }
}
