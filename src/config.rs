//! Configuración en `config.toml` dentro de la carpeta de datos.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const PUERTO_POR_DEFECTO: u16 = 8787;

/// Dónde se muestra CountIA.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    /// Su propia ventana (Tauri), sin abrir ningún puerto.
    #[default]
    Ventana,
    /// Una pestaña del navegador, con el servidor en `127.0.0.1` y el icono de la bandeja.
    Navegador,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Abrir CountIA en su propia ventana o en el navegador.
    pub modo: Modo,
    /// Puerto en 127.0.0.1 donde escucha la web.
    pub puerto: u16,
    /// Servir por HTTPS con un certificado autofirmado (el navegador mostrará un aviso).
    pub https: bool,
    /// Abrir el navegador automáticamente al arrancar (solo en modo navegador).
    pub abrir_navegador: bool,
    /// Comprobar una vez al día si hay una versión nueva (solo se descarga un fichero pequeño).
    pub buscar_actualizaciones: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            modo: Modo::Ventana,
            puerto: PUERTO_POR_DEFECTO,
            https: false,
            abrir_navegador: true,
            buscar_actualizaciones: true,
        }
    }
}

const CABECERA: &str = "\
# Configuración de CountIA.
# Los cambios se aplican al reiniciar la aplicación.
#
# modo            -> \"ventana\" (su propia ventana) o \"navegador\" (una pestaña del navegador)
# Solo en modo navegador:
# puerto          -> puerto local (solo accesible desde este ordenador)
# https           -> true para usar HTTPS con certificado autofirmado
#                    (el navegador mostrará una advertencia de seguridad)
# abrir_navegador -> abrir la web automáticamente al arrancar
#
# buscar_actualizaciones -> comprobar cada día si hay una versión nueva de CountIA

";

impl Config {
    /// Lee la configuración. Si el fichero no existe lo crea con los valores por defecto.
    /// Si está mal escrito, se usan los valores por defecto sin sobrescribirlo.
    pub fn cargar(ruta: &Path) -> Self {
        match std::fs::read_to_string(ruta) {
            Ok(texto) => match toml::from_str::<Config>(&texto) {
                Ok(c) => c.saneada(),
                Err(e) => {
                    tracing::warn!("config.toml no válido, se usan valores por defecto: {e}");
                    Self::default()
                }
            },
            Err(_) => {
                let c = Self::default();
                if let Err(e) = c.guardar(ruta) {
                    tracing::warn!("no se pudo crear config.toml: {e:#}");
                }
                c
            }
        }
    }

    pub fn guardar(&self, ruta: &Path) -> Result<()> {
        let cuerpo = toml::to_string(self).context("serializando la configuración")?;
        std::fs::write(ruta, format!("{CABECERA}{cuerpo}"))
            .with_context(|| format!("escribiendo {}", ruta.display()))
    }

    fn saneada(mut self) -> Self {
        if self.puerto == 0 {
            self.puerto = PUERTO_POR_DEFECTO;
        }
        self
    }

    pub fn url(&self) -> String {
        let esquema = if self.https { "https" } else { "http" };
        format!("{esquema}://127.0.0.1:{}/", self.puerto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crea_por_defecto_y_relee() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("config.toml");
        let c = Config::cargar(&ruta);
        assert_eq!(c, Config::default());
        assert!(ruta.exists());
        assert_eq!(Config::cargar(&ruta), Config::default());
    }

    #[test]
    fn valores_parciales_y_erroneos() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("config.toml");
        std::fs::write(&ruta, "puerto = 9000\n").unwrap();
        let c = Config::cargar(&ruta);
        assert_eq!(c.puerto, 9000);
        assert!(c.abrir_navegador);
        // Los config.toml de la 0.2.x no tienen `modo`: se abre la ventana.
        assert_eq!(c.modo, Modo::Ventana);

        std::fs::write(&ruta, "modo = \"navegador\"\n").unwrap();
        assert_eq!(Config::cargar(&ruta).modo, Modo::Navegador);

        std::fs::write(&ruta, "puerto = \"no\"").unwrap();
        assert_eq!(Config::cargar(&ruta), Config::default());
    }

    #[test]
    fn url() {
        let mut c = Config::default();
        assert_eq!(c.url(), "http://127.0.0.1:8787/");
        c.https = true;
        assert_eq!(c.url(), "https://127.0.0.1:8787/");
    }
}
