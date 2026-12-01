//! Migraciones versionadas con `PRAGMA user_version`.
//!
//! Cada elemento de [`MIGRACIONES`] lleva la BD de la versión `i` a la `i + 1`. Nunca se
//! modifica una migración ya publicada: los cambios se añaden como una migración nueva al final.

use anyhow::{Context, Result, bail};
use rusqlite::Connection;

const MIGRACIONES: &[&str] = &[V1, V2, V3];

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

/// v2: hojas de cálculo. SQLite no permite cambiar un `CHECK`, así que `perfiles_banco` se
/// reconstruye para admitir el formato `excel` (ninguna tabla la referencia). Se añade el perfil
/// del Excel de Kutxabank: título, fila vacía, cabecera `fecha | concepto | fecha valor |
/// importe | saldo`, fila vacía y movimientos (fechas como texto, importes como número).
const V2: &str = r#"
CREATE TABLE perfiles_banco_v2 (
    id      INTEGER PRIMARY KEY,
    nombre  TEXT NOT NULL UNIQUE,
    formato TEXT NOT NULL CHECK (formato IN ('auto', 'csv', 'xml', 'excel')),
    config  TEXT NOT NULL DEFAULT '{}',
    activo  INTEGER NOT NULL DEFAULT 1
);
INSERT INTO perfiles_banco_v2 (id, nombre, formato, config, activo)
    SELECT id, nombre, formato, config, activo FROM perfiles_banco;
DROP TABLE perfiles_banco;
ALTER TABLE perfiles_banco_v2 RENAME TO perfiles_banco;

INSERT OR IGNORE INTO perfiles_banco (nombre, formato, config) VALUES
    ('Kutxabank (Excel)', 'excel',
     '{"formatos_fecha":["%d/%m/%Y"],"columnas":{"fecha":1,"concepto":2,"importe":4,"saldo":5}}');

-- Abreviaturas de Kutxabank. Solo si la categoría sigue existiendo (el usuario puede haberla
-- borrado) y si no hay ya una regla con el mismo patrón y signo.
WITH nuevas(patron, signo, categoria_id, prioridad) AS (VALUES
    ('TARJ.',    'ambos',   8, 115),
    ('TRASPASO', 'ingreso', 4, 100),
    ('TRASPASO', 'gasto',   5, 100),
    ('OP.NET',   'ingreso', 4,  95),
    ('OP.NET',   'gasto',   5,  95))
INSERT INTO reglas (tipo, patron, signo, categoria_id, prioridad)
    SELECT 'contiene', n.patron, n.signo, n.categoria_id, n.prioridad FROM nuevas n
    WHERE EXISTS (SELECT 1 FROM categorias c WHERE c.id = n.categoria_id)
      AND NOT EXISTS (SELECT 1 FROM reglas r WHERE r.patron = n.patron AND r.signo = n.signo);
"#;

/// v3: facturas. Datos del emisor (una sola fila, en JSON), plantillas HTML, facturas y sus
/// líneas. El número visible de una factura es `serie + año + "-" + correlativo`, único por serie
/// y año. Se carga una plantilla básica (sin comillas simples, para no tener que escaparlas).
const V3: &str = r#"
CREATE TABLE facturacion_emisor (
    id    INTEGER PRIMARY KEY CHECK (id = 1),
    datos TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE plantillas_factura (
    id             INTEGER PRIMARY KEY,
    nombre         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    html           TEXT NOT NULL,
    creada_en      TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    actualizada_en TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE facturas (
    id                INTEGER PRIMARY KEY,
    serie             TEXT NOT NULL,
    anio              INTEGER NOT NULL,
    correlativo       INTEGER NOT NULL,
    fecha             TEXT NOT NULL,
    vencimiento       TEXT,
    plantilla_id      INTEGER REFERENCES plantillas_factura(id) ON DELETE SET NULL,
    emisor            TEXT NOT NULL DEFAULT '{}',
    cliente_nombre    TEXT NOT NULL,
    cliente_nif       TEXT NOT NULL DEFAULT '',
    cliente_direccion TEXT NOT NULL DEFAULT '',
    cliente_email     TEXT NOT NULL DEFAULT '',
    irpf_pct          INTEGER NOT NULL DEFAULT 0,
    notas             TEXT NOT NULL DEFAULT '',
    base_cent         INTEGER NOT NULL,
    iva_cent          INTEGER NOT NULL,
    irpf_cent         INTEGER NOT NULL,
    total_cent        INTEGER NOT NULL,
    creada_en         TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    UNIQUE (serie, anio, correlativo)
);
CREATE INDEX ix_facturas_fecha ON facturas(fecha);

CREATE TABLE factura_lineas (
    factura_id  INTEGER NOT NULL REFERENCES facturas(id) ON DELETE CASCADE,
    orden       INTEGER NOT NULL,
    concepto    TEXT NOT NULL,
    cantidad    INTEGER NOT NULL,
    precio_cent INTEGER NOT NULL,
    iva_pct     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (factura_id, orden)
);

INSERT INTO facturacion_emisor (id, datos) VALUES (1, '{"serie":"F"}');

INSERT INTO plantillas_factura (nombre, html) VALUES ('Básica', '<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Factura {{numero}}</title>
<style>
  @page { size: A4; margin: 18mm; }
  body { font-family: Arial, Helvetica, sans-serif; font-size: 11pt; color: #222; margin: 0; }
  .hoja { max-width: 180mm; margin: 0 auto; padding: 8mm 0; }
  .cabecera { display: flex; justify-content: space-between; align-items: flex-start; gap: 2em; }
  h1 { font-size: 22pt; margin: 0 0 4pt; color: #1f3a5f; }
  .datos-factura td { padding: 1pt 6pt 1pt 0; }
  .partes { display: flex; gap: 2em; margin: 16pt 0; }
  .parte { flex: 1; border: 1px solid #ccd; border-radius: 4pt; padding: 8pt 10pt; }
  .parte h2 { font-size: 9pt; text-transform: uppercase; color: #667; margin: 0 0 4pt; }
  table.lineas { width: 100%; border-collapse: collapse; margin-top: 8pt; }
  table.lineas th { background: #1f3a5f; color: #fff; text-align: left; padding: 5pt; font-size: 10pt; }
  table.lineas td { border-bottom: 1px solid #dde; padding: 5pt; vertical-align: top; }
  .num { text-align: right; white-space: nowrap; }
  .totales { margin: 12pt 0 0 auto; border-collapse: collapse; min-width: 60mm; }
  .totales td { padding: 3pt 6pt; }
  .totales tr.total td { border-top: 2px solid #1f3a5f; font-size: 13pt; font-weight: bold; }
  .notas { margin-top: 18pt; font-size: 10pt; color: #444; }
  .pie { margin-top: 24pt; font-size: 9pt; color: #667; border-top: 1px solid #dde; padding-top: 6pt; }
</style>
</head>
<body>
<div class="hoja">
  <div class="cabecera">
    <div>
      <h1>FACTURA</h1>
      <table class="datos-factura">
        <tr><td>Número:</td><td><strong>{{numero}}</strong></td></tr>
        <tr><td>Fecha:</td><td>{{fecha}}</td></tr>
        {{#vencimiento}}<tr><td>Vencimiento:</td><td>{{vencimiento}}</td></tr>{{/vencimiento}}
      </table>
    </div>
    <div class="num">
      <strong>{{emisor_nombre}}</strong><br>
      {{#emisor_nif}}NIF: {{emisor_nif}}<br>{{/emisor_nif}}
      {{emisor_direccion}}
    </div>
  </div>

  <div class="partes">
    <div class="parte">
      <h2>Cliente</h2>
      <strong>{{cliente_nombre}}</strong><br>
      {{#cliente_nif}}NIF: {{cliente_nif}}<br>{{/cliente_nif}}
      {{cliente_direccion}}
    </div>
  </div>

  <table class="lineas">
    <thead>
      <tr><th>Concepto</th><th class="num">Cantidad</th><th class="num">Precio</th><th class="num">IVA</th><th class="num">Importe</th></tr>
    </thead>
    <tbody>
      {{#lineas}}
      <tr>
        <td>{{linea.concepto}}</td>
        <td class="num">{{linea.cantidad}}</td>
        <td class="num">{{linea.precio}}</td>
        <td class="num">{{linea.iva_pct}} %</td>
        <td class="num">{{linea.importe}}</td>
      </tr>
      {{/lineas}}
    </tbody>
  </table>

  <table class="totales">
    <tr><td>Base imponible</td><td class="num">{{base}}</td></tr>
    {{#desglose_iva}}
    <tr><td>IVA {{iva.tipo}} % sobre {{iva.base}}</td><td class="num">{{iva.cuota}}</td></tr>
    {{/desglose_iva}}
    {{#hay_irpf}}<tr><td>Retención IRPF {{irpf_pct}} %</td><td class="num">-{{irpf}}</td></tr>{{/hay_irpf}}
    <tr class="total"><td>TOTAL</td><td class="num">{{total}}</td></tr>
  </table>

  {{#notas}}<div class="notas">{{notas}}</div>{{/notas}}

  <div class="pie">
    {{#emisor_iban}}Forma de pago: transferencia a la cuenta {{emisor_iban}}.<br>{{/emisor_iban}}
    {{emisor_email}} {{emisor_telefono}}
  </div>
</div>
</body>
</html>
');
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

    /// La v2 reconstruye `perfiles_banco` sin perder lo que el usuario tenía, y no falla si
    /// ha borrado categorías o ya tiene reglas o un perfil con el mismo nombre.
    #[test]
    fn v2_respeta_los_datos_del_usuario() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO perfiles_banco (nombre, formato, config, activo)
                 VALUES ('Mi banco', 'csv', '{\"separador\":\";\"}', 0);
             DELETE FROM categorias WHERE id = 8;
             INSERT INTO reglas (tipo, patron, signo, categoria_id) VALUES ('contiene', 'OP.NET', 'gasto', 6);",
        )
        .unwrap();

        aplicar(&mut conn).unwrap();

        let perfiles: Vec<(String, String, String, bool)> = conn
            .prepare("SELECT nombre, formato, config, activo FROM perfiles_banco ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(perfiles.len(), 3);
        assert_eq!(
            perfiles[1],
            (
                "Mi banco".into(),
                "csv".into(),
                r#"{"separador":";"}"#.into(),
                false
            )
        );
        assert_eq!(perfiles[2].0, "Kutxabank (Excel)");
        assert_eq!(perfiles[2].1, "excel");

        let reglas = |patron: &str| -> Vec<(String, i64)> {
            conn.prepare("SELECT signo, categoria_id FROM reglas WHERE patron = ?1 ORDER BY signo")
                .unwrap()
                .query_map([patron], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert!(reglas("TARJ.").is_empty(), "su categoría (8) ya no existe");
        // La regla del usuario se conserva y solo se añade la que faltaba.
        assert_eq!(
            reglas("OP.NET"),
            [("gasto".into(), 6), ("ingreso".into(), 4)]
        );
        assert_eq!(reglas("TRASPASO").len(), 2);
    }

    #[test]
    fn rechaza_bd_mas_nueva() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 999).unwrap();
        assert!(aplicar(&mut conn).is_err());
    }
}
