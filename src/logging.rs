//! Logs a `countia.log` en la carpeta `logs` de los datos.
//!
//! El fichero activo siempre se llama `countia.log`. Al cambiar de día se renombra a
//! `countia-AAAA-MM-DD.log` y se conservan los últimos [`DIAS_CONSERVADOS`].

use anyhow::Result;
use chrono::{DateTime, Local, NaiveDate};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

pub const DIAS_CONSERVADOS: usize = 30;
const NOMBRE: &str = "countia.log";

/// Inicializa `tracing`. Hay que mantener vivo el guard devuelto hasta el final del programa.
pub fn iniciar(dir: &Path) -> Result<WorkerGuard> {
    let escritor = LogRotativo::abrir(dir, DIAS_CONSERVADOS)?;
    let (no_bloqueante, guard) = tracing_appender::non_blocking(escritor);
    let filtro = EnvFilter::try_from_env("COUNTIA_LOG").unwrap_or_else(|_| EnvFilter::new("info"));

    let capa_fichero = fmt::layer().with_ansi(false).with_writer(no_bloqueante);
    let capa_consola = cfg!(debug_assertions).then(|| fmt::layer().with_writer(io::stderr));

    tracing_subscriber::registry()
        .with(filtro)
        .with(capa_fichero)
        .with(capa_consola)
        .try_init()
        .ok();

    // Sin consola en Windows: los pánicos solo quedarían registrados aquí.
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("pánico: {info}");
        anterior(info);
    }));
    Ok(guard)
}

/// Escritor con rotación diaria que mantiene el nombre `countia.log` para el fichero activo.
pub struct LogRotativo {
    dir: PathBuf,
    conservar: usize,
    fecha: NaiveDate,
    fichero: Option<File>,
}

impl LogRotativo {
    pub fn abrir(dir: &Path, conservar: usize) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let hoy = Local::now().date_naive();
        let activo = dir.join(NOMBRE);
        if let Some(fecha) = fecha_modificacion(&activo)
            && fecha != hoy
        {
            rotar(dir, fecha)?;
        }
        let s = Self {
            dir: dir.to_path_buf(),
            conservar,
            fecha: hoy,
            fichero: Some(abrir_activo(dir)?),
        };
        s.purgar();
        Ok(s)
    }

    fn comprobar_dia(&mut self) -> io::Result<()> {
        let hoy = Local::now().date_naive();
        if hoy != self.fecha {
            // Hay que cerrar antes de renombrar (Windows no permite renombrar ficheros abiertos).
            self.fichero = None;
            rotar(&self.dir, self.fecha)?;
            self.fichero = Some(abrir_activo(&self.dir)?);
            self.fecha = hoy;
            self.purgar();
        }
        Ok(())
    }

    fn purgar(&self) {
        let Ok(entradas) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut rotados: Vec<PathBuf> = entradas
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("countia-") && n.ends_with(".log"))
            })
            .collect();
        rotados.sort();
        let sobran = rotados.len().saturating_sub(self.conservar);
        for p in &rotados[..sobran] {
            let _ = fs::remove_file(p);
        }
    }
}

impl Write for LogRotativo {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.comprobar_dia()?;
        match self.fichero.as_mut() {
            Some(f) => f.write(buf),
            None => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.fichero.as_mut() {
            Some(f) => f.flush(),
            None => Ok(()),
        }
    }
}

fn abrir_activo(dir: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(NOMBRE))
}

fn fecha_modificacion(ruta: &Path) -> Option<NaiveDate> {
    let m = fs::metadata(ruta).ok()?.modified().ok()?;
    Some(DateTime::<Local>::from(m).date_naive())
}

fn rotar(dir: &Path, fecha: NaiveDate) -> io::Result<()> {
    let activo = dir.join(NOMBRE);
    if !activo.exists() {
        return Ok(());
    }
    let mut destino = dir.join(format!("countia-{fecha}.log"));
    let mut n = 1;
    while destino.exists() {
        destino = dir.join(format!("countia-{fecha}-{n}.log"));
        n += 1;
    }
    fs::rename(activo, destino)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rota_fichero_de_otro_dia_y_purga() {
        let dir = tempfile::tempdir().unwrap();
        let activo = dir.path().join(NOMBRE);
        fs::write(&activo, "viejo\n").unwrap();
        let ayer = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
        File::options()
            .write(true)
            .open(&activo)
            .unwrap()
            .set_modified(ayer)
            .unwrap();
        for d in 1..=5 {
            fs::write(dir.path().join(format!("countia-2020-01-0{d}.log")), "x").unwrap();
        }

        let mut log = LogRotativo::abrir(dir.path(), 3).unwrap();
        log.write_all(b"nuevo\n").unwrap();
        log.flush().unwrap();

        assert_eq!(fs::read_to_string(&activo).unwrap(), "nuevo\n");
        let rotados = fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                let n = e.as_ref().unwrap().file_name();
                n.to_string_lossy().starts_with("countia-")
            })
            .count();
        assert_eq!(rotados, 3);
    }
}
