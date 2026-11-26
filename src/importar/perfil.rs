//! Perfiles de banco: describen cómo leer el extracto de un banco concreto.
//!
//! Se guardan en la tabla `perfiles_banco` (columna `config` en JSON), de modo que se pueden
//! añadir bancos sin recompilar. Un perfil con la configuración vacía (`{}`) detecta todo
//! automáticamente (separador, decimales, cabecera y columnas).
//!
//! Ejemplo de perfil CSV con columnas fijas (numeradas desde 1):
//! ```json
//! { "separador": ";", "decimal": "coma", "formatos_fecha": ["%d/%m/%Y"],
//!   "saltar_inicio": 4, "saltar_fin": 1,
//!   "columnas": { "fecha": 1, "concepto": 3, "importe": 4, "saldo": 5 } }
//! ```
//!
//! Ejemplo de perfil XML (rutas relativas al elemento de cada movimiento):
//! ```json
//! { "xml": { "registro": "Movimiento", "fecha": "Fecha", "concepto": "Concepto",
//!            "importe": "Importe", "saldo": "Saldo" } }
//! ```

use super::dinero::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatoPerfil {
    Auto,
    Csv,
    Xml,
    /// Hoja de cálculo (Excel u OpenDocument). Se configura igual que un CSV.
    Excel,
}

impl FormatoPerfil {
    pub fn desde_texto(s: &str) -> Self {
        match s {
            "csv" => Self::Csv,
            "xml" => Self::Xml,
            "excel" => Self::Excel,
            _ => Self::Auto,
        }
    }

    pub fn como_texto(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Csv => "csv",
            Self::Xml => "xml",
            Self::Excel => "excel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DecimalCfg {
    #[default]
    Auto,
    Coma,
    Punto,
}

impl From<DecimalCfg> for Decimal {
    fn from(d: DecimalCfg) -> Self {
        match d {
            DecimalCfg::Auto => Decimal::Auto,
            DecimalCfg::Coma => Decimal::Coma,
            DecimalCfg::Punto => Decimal::Punto,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigPerfil {
    /// Separador de campos CSV. `None` = detectar (`;`, tabulador, `,`, `|`).
    pub separador: Option<char>,
    pub decimal: DecimalCfg,
    /// Formatos `chrono` (p. ej. `%d/%m/%Y`). Vacío = formatos habituales.
    pub formatos_fecha: Vec<String>,
    /// Filas a descartar al principio y al final del fichero (CSV).
    pub saltar_inicio: usize,
    pub saltar_fin: usize,
    /// Columnas fijas (desde 1). Si no se indica `fecha`, se busca la fila de cabecera.
    pub columnas: Columnas,
    pub xml: ConfigXml,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Columnas {
    pub fecha: Option<usize>,
    pub concepto: Option<usize>,
    /// Columnas adicionales que se añaden al concepto (p. ej. "Más datos").
    pub concepto_extra: Vec<usize>,
    pub importe: Option<usize>,
    /// Bancos que separan cargos y abonos en dos columnas.
    pub cargo: Option<usize>,
    pub abono: Option<usize>,
    pub saldo: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigXml {
    /// Nombre del elemento que representa un movimiento. `None` = detectar.
    pub registro: Option<String>,
    pub fecha: Option<String>,
    pub concepto: Option<String>,
    pub importe: Option<String>,
    pub saldo: Option<String>,
    /// Elemento con el indicador crédito/débito (`CRDT`/`DBIT`, como en CAMT.053).
    pub signo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Perfil {
    pub id: i64,
    pub nombre: String,
    pub formato: FormatoPerfil,
    pub config: ConfigPerfil,
}

impl Perfil {
    /// Perfil genérico de detección automática (el mismo que se crea en la migración v1).
    pub fn generico() -> Self {
        Self {
            id: 0,
            nombre: "Genérico (detección automática)".into(),
            formato: FormatoPerfil::Auto,
            config: ConfigPerfil::default(),
        }
    }
}

/// Perfiles activos de la BD. Un perfil con JSON no válido se descarta con un aviso en el log.
pub fn cargar(conn: &rusqlite::Connection) -> anyhow::Result<Vec<Perfil>> {
    // Los perfiles de un banco concreto van antes que los automáticos: en caso de empate al
    // importar, gana el primero, y el del banco describe mejor de dónde viene el extracto.
    let mut st = conn.prepare(
        "SELECT id, nombre, formato, config FROM perfiles_banco WHERE activo = 1
         ORDER BY formato = 'auto', id",
    )?;
    let filas = st
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut v = Vec::new();
    for (id, nombre, formato, config) in filas {
        match serde_json::from_str::<ConfigPerfil>(&config) {
            Ok(config) => v.push(Perfil {
                id,
                nombre,
                formato: FormatoPerfil::desde_texto(&formato),
                config,
            }),
            Err(e) => tracing::warn!("perfil «{nombre}» descartado: configuración no válida: {e}"),
        }
    }
    if v.is_empty() {
        v.push(Perfil::generico());
    }
    Ok(v)
}
