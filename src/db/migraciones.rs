//! Migraciones versionadas con `PRAGMA user_version`.
//!
//! Cada elemento de [`MIGRACIONES`] lleva la BD de la versión `i` a la `i + 1`. Nunca se
//! modifica una migración ya publicada: los cambios se añaden como una migración nueva al final.

use anyhow::{Context, Result, bail};
use rusqlite::Connection;

const MIGRACIONES: &[&str] = &[V1];

const V1: &str = r#"
CREATE TABLE categorias (
    id      INTEGER PRIMARY KEY,
    nombre  TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color   TEXT NOT NULL DEFAULT '#6b7280'
);

CREATE TABLE reglas (
    id           INTEGER PRIMARY KEY,
    tipo         TEXT NOT NULL CHECK (tipo IN ('contiene', 'empieza', 'regex')),
    patron       TEXT NOT NULL,
    signo        TEXT NOT NULL DEFAULT 'ambos' CHECK (signo IN ('ambos', 'ingreso', 'gasto')),
    categoria_id INTEGER NOT NULL REFERENCES categorias(id) ON DELETE CASCADE,
    prioridad    INTEGER NOT NULL DEFAULT 100,
    activa       INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE perfiles_banco (
    id      INTEGER PRIMARY KEY,
    nombre  TEXT NOT NULL UNIQUE,
    formato TEXT NOT NULL CHECK (formato IN ('auto', 'csv', 'xml')),
    config  TEXT NOT NULL DEFAULT '{}',
    activo  INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE importaciones (
    id         INTEGER PRIMARY KEY,
    fichero    TEXT NOT NULL,
    sha256     TEXT NOT NULL,
    formato    TEXT NOT NULL,
    perfil     TEXT NOT NULL,
    fecha      TEXT NOT NULL,
    filas      INTEGER NOT NULL,
    nuevos     INTEGER NOT NULL,
    duplicados INTEGER NOT NULL,
    errores    INTEGER NOT NULL
);

CREATE TABLE importacion_errores (
    importacion_id INTEGER NOT NULL REFERENCES importaciones(id) ON DELETE CASCADE,
    fila           INTEGER NOT NULL,
    motivo         TEXT NOT NULL,
    contenido      TEXT NOT NULL
);

CREATE TABLE movimientos (
    id               INTEGER PRIMARY KEY,
    fecha            TEXT NOT NULL,
    concepto         TEXT NOT NULL,
    concepto_norm    TEXT NOT NULL,
    importe_cent     INTEGER NOT NULL,
    saldo_cent       INTEGER,
    categoria_id     INTEGER REFERENCES categorias(id) ON DELETE SET NULL,
    origen_categoria TEXT NOT NULL DEFAULT 'auto' CHECK (origen_categoria IN ('auto', 'manual')),
    regla_id         INTEGER REFERENCES reglas(id) ON DELETE SET NULL,
    importacion_id   INTEGER NOT NULL REFERENCES importaciones(id),
    nota             TEXT,
    huella           TEXT NOT NULL UNIQUE,
    creado_en        TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX ix_movimientos_fecha     ON movimientos(fecha);
CREATE INDEX ix_movimientos_categoria ON movimientos(categoria_id);

INSERT INTO categorias (id, nombre, color) VALUES
    (1, 'Tasas DGT',                 '#dc2626'),
    (2, 'Bizum',                     '#0891b2'),
    (3, 'Ingreso en cajero',         '#16a34a'),
    (4, 'Transferencias recibidas',  '#2563eb'),
    (5, 'Transferencias emitidas',   '#7c3aed'),
    (6, 'Recibos y domiciliaciones', '#ea580c'),
    (7, 'Comisiones bancarias',      '#be123c'),
    (8, 'TPV / tarjeta',             '#ca8a04');

INSERT INTO reglas (tipo, patron, signo, categoria_id, prioridad) VALUES
    ('contiene', 'MODELO 791',       'ambos',   1, 200),
    ('contiene', 'JEFATURA',         'ambos',   1, 190),
    ('contiene', 'DGT',              'ambos',   1, 180),
    ('contiene', 'TASA',             'gasto',   1, 170),
    ('contiene', 'BIZUM',            'ambos',   2, 160),
    ('contiene', 'INGRESO EFECTIVO', 'ingreso', 3, 150),
    ('contiene', 'CAJERO',           'ingreso', 3, 140),
    ('contiene', 'COMISION',         'gasto',   7, 130),
    ('contiene', 'TPV',              'ambos',   8, 120),
    ('contiene', 'TARJETA',          'ambos',   8, 110),
    ('contiene', 'TRANSF',           'ingreso', 4, 100),
    ('contiene', 'TRANSF',           'gasto',   5, 100),
    ('contiene', 'RECIBO',           'gasto',   6,  90),
    ('contiene', 'ADEUDO',           'gasto',   6,  90),
    ('contiene', 'DOMICILIACION',    'gasto',   6,  90);

INSERT INTO perfiles_banco (nombre, formato, config) VALUES
    ('Genérico (detección automática)', 'auto', '{}');
"#;

/// Aplica las migraciones pendientes, cada una en su propia transacción.
pub fn aplicar(conn: &mut Connection) -> Result<()> {
    let actual: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let actual = usize::try_from(actual).unwrap_or(usize::MAX);
    if actual > MIGRACIONES.len() {
        bail!(
            "la base de datos es de una versión más nueva de CountIA (esquema v{actual}); \
             actualiza el programa"
        );
    }
    for (i, sql) in MIGRACIONES.iter().enumerate().skip(actual) {
        let version = i + 1;
        let tx = conn.transaction()?;
        tx.execute_batch(sql)
            .with_context(|| format!("aplicando la migración v{version}"))?;
        tx.pragma_update(None, "user_version", version as i64)?;
        tx.commit()?;
        tracing::info!("migración v{version} aplicada");
    }
    Ok(())
}

pub fn version_actual() -> usize {
    MIGRACIONES.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aplica_e_idempotente() {
        let mut conn = Connection::open_in_memory().unwrap();
        aplicar(&mut conn).unwrap();
        aplicar(&mut conn).unwrap();
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v as usize, version_actual());
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM categorias", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 8);
    }

    #[test]
    fn rechaza_bd_mas_nueva() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 999).unwrap();
        assert!(aplicar(&mut conn).is_err());
    }
}
