//! Guardado de una importación en la BD, con deduplicación por huella.

use super::{Analisis, ErrorFila, Movimiento};
use crate::texto::normalizar;
use anyhow::Result;
use rusqlite::{Connection, params};
use serde::Serialize;

/// `(categoria_id, regla_id)` asignados por el motor de reglas.
pub type Clasificacion = Option<(i64, i64)>;

#[derive(Debug, Clone, Serialize)]
pub struct Resultado {
    pub importacion_id: i64,
    pub nuevos: usize,
    pub duplicados: usize,
    pub ignoradas: usize,
    pub errores: Vec<ErrorFila>,
}

/// Cuántos de estos movimientos ya están en la BD (para la vista previa).
pub fn contar_existentes(conn: &Connection, movs: &[Movimiento]) -> Result<usize> {
    let mut st =
        conn.prepare_cached("SELECT EXISTS(SELECT 1 FROM movimientos WHERE huella = ?1)")?;
    let mut n = 0;
    for m in movs {
        if st.query_row([&m.huella], |r| r.get::<_, bool>(0))? {
            n += 1;
        }
    }
    Ok(n)
}

/// Guarda la importación en una sola transacción. Los movimientos cuya huella ya existe se
/// cuentan como duplicados y no se insertan.
pub fn guardar(
    conn: &mut Connection,
    fichero: &str,
    sha256: &str,
    a: &Analisis,
    clasificar: &dyn Fn(&str, i64) -> Clasificacion,
) -> Result<Resultado> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO importaciones
            (fichero, sha256, formato, perfil, fecha, filas, nuevos, duplicados, errores)
         VALUES (?1, ?2, ?3, ?4, datetime('now', 'localtime'), ?5, 0, 0, ?6)",
        params![
            fichero,
            sha256,
            match a.formato {
                super::Formato::Csv => "csv",
                super::Formato::Xml => "xml",
                super::Formato::Excel => "excel",
            },
            a.perfil,
            (a.movimientos.len() + a.errores.len()) as i64,
            a.errores.len() as i64,
        ],
    )?;
    let id = tx.last_insert_rowid();

    let mut nuevos = 0usize;
    {
        let mut ins = tx.prepare(
            "INSERT INTO movimientos
                (fecha, concepto, concepto_norm, importe_cent, saldo_cent,
                 categoria_id, regla_id, importacion_id, huella)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(huella) DO NOTHING",
        )?;
        for m in &a.movimientos {
            let norm = normalizar(&m.concepto);
            let c = clasificar(&norm, m.importe_cent);
            nuevos += ins.execute(params![
                m.fecha.to_string(),
                m.concepto,
                norm,
                m.importe_cent,
                m.saldo_cent,
                c.map(|x| x.0),
                c.map(|x| x.1),
                id,
                m.huella,
            ])?;
        }
        let mut ins_err = tx.prepare(
            "INSERT INTO importacion_errores (importacion_id, fila, motivo, contenido)
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for e in &a.errores {
            ins_err.execute(params![id, e.fila as i64, e.motivo, e.contenido])?;
        }
    }
    let duplicados = a.movimientos.len() - nuevos;
    tx.execute(
        "UPDATE importaciones SET nuevos = ?1, duplicados = ?2 WHERE id = ?3",
        params![nuevos as i64, duplicados as i64, id],
    )?;
    tx.commit()?;
    tracing::info!(
        "importado «{fichero}»: {nuevos} nuevos, {duplicados} duplicados, {} errores",
        a.errores.len()
    );
    Ok(Resultado {
        importacion_id: id,
        nuevos,
        duplicados,
        ignoradas: a.ignoradas,
        errores: a.errores.clone(),
    })
}
