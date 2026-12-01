//! Plantillas HTML de factura guardadas en la base de datos.

use super::motor::Plantilla;
use crate::web::error::validacion;
use anyhow::Result;
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Tamaño máximo del HTML de una plantilla (las imágenes van incrustadas).
pub const MAX_HTML: usize = 5 * 1024 * 1024;

/// Marcadores disponibles, con su explicación para la interfaz.
pub const MARCADORES: &[(&str, &str)] = &[
    ("numero", "Número de la factura (p. ej. F2026-0001)"),
    ("serie", "Serie de la factura"),
    ("fecha", "Fecha de la factura"),
    ("vencimiento", "Fecha de vencimiento (puede estar vacía)"),
    ("emisor_nombre", "Tu nombre o el de tu empresa"),
    ("emisor_nif", "Tu NIF o CIF"),
    ("emisor_direccion", "Tu dirección"),
    ("emisor_email", "Tu correo electrónico"),
    ("emisor_telefono", "Tu teléfono"),
    ("emisor_iban", "Tu cuenta bancaria (IBAN)"),
    ("cliente_nombre", "Nombre del cliente"),
    ("cliente_nif", "NIF del cliente"),
    ("cliente_direccion", "Dirección del cliente"),
    ("cliente_email", "Correo del cliente"),
    (
        "lineas",
        "Bloque que se repite por cada línea: {{#lineas}} … {{/lineas}}",
    ),
    (
        "linea.n",
        "Número de la línea (1, 2, 3…), dentro de {{#lineas}}",
    ),
    (
        "linea.concepto",
        "Concepto de la línea, dentro de {{#lineas}}",
    ),
    (
        "linea.cantidad",
        "Cantidad de la línea, dentro de {{#lineas}}",
    ),
    ("linea.precio", "Precio por unidad, dentro de {{#lineas}}"),
    (
        "linea.iva_pct",
        "Tipo de IVA de la línea (21, 10, 4, 0…), dentro de {{#lineas}}",
    ),
    (
        "linea.importe",
        "Importe de la línea sin IVA, dentro de {{#lineas}}",
    ),
    (
        "desglose_iva",
        "Bloque que se repite por cada tipo de IVA: {{#desglose_iva}} … {{/desglose_iva}}",
    ),
    ("iva.tipo", "Tipo de IVA, dentro de {{#desglose_iva}}"),
    (
        "iva.base",
        "Base imponible de ese tipo, dentro de {{#desglose_iva}}",
    ),
    (
        "iva.cuota",
        "Cuota de IVA de ese tipo, dentro de {{#desglose_iva}}",
    ),
    ("base", "Base imponible total (sin IVA)"),
    ("iva", "Total de IVA"),
    (
        "hay_irpf",
        "Bloque que solo sale si hay retención: {{#hay_irpf}} … {{/hay_irpf}}",
    ),
    ("irpf_pct", "Porcentaje de retención de IRPF"),
    ("irpf", "Importe de la retención de IRPF"),
    ("total", "Total a pagar"),
    ("notas", "Notas de la factura (puede estar vacía)"),
];

pub fn es_marcador(nombre: &str) -> bool {
    MARCADORES.iter().any(|(m, _)| *m == nombre)
}

#[derive(Debug, Clone, Serialize)]
pub struct PlantillaGuardada {
    pub id: i64,
    pub nombre: String,
    pub html: String,
    pub actualizada_en: String,
    /// Facturas que la usan.
    pub facturas: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResumenPlantilla {
    pub id: i64,
    pub nombre: String,
    pub actualizada_en: String,
    pub facturas: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatosPlantilla {
    pub nombre: String,
    pub html: String,
}

/// Comprueba la sintaxis y devuelve avisos (marcadores que no existen) sin impedir guardarla.
pub fn revisar(html: &str) -> Result<(Plantilla, Vec<String>)> {
    if html.len() > MAX_HTML {
        return Err(validacion(format!(
            "La plantilla es demasiado grande (máximo {} MB)",
            MAX_HTML / 1024 / 1024
        )));
    }
    let p = Plantilla::analizar(html).map_err(validacion)?;
    let mut avisos: Vec<String> = p
        .marcadores()
        .into_iter()
        .filter(|m| !es_marcador(m))
        .map(|m| format!("El marcador {{{{{m}}}}} no existe y saldrá vacío"))
        .collect();
    let usados = p.marcadores();
    if usados.iter().any(|m| m.starts_with("linea.")) && !usados.contains("lineas") {
        avisos.push(
            "Los marcadores {{linea.…}} solo funcionan dentro de un bloque {{#lineas}} … {{/lineas}}"
                .into(),
        );
    }
    if !usados.contains("lineas") {
        avisos.push("La plantilla no muestra las líneas de la factura ({{#lineas}})".into());
    }
    if !usados.contains("total") {
        avisos.push("La plantilla no muestra el total ({{total}})".into());
    }
    Ok((p, avisos))
}

fn validar(d: &DatosPlantilla) -> Result<String> {
    let nombre = d.nombre.trim().to_string();
    if nombre.is_empty() {
        return Err(validacion("La plantilla necesita un nombre"));
    }
    if nombre.chars().count() > 80 {
        return Err(validacion(
            "El nombre es demasiado largo (máximo 80 letras)",
        ));
    }
    if d.html.trim().is_empty() {
        return Err(validacion("La plantilla está vacía"));
    }
    revisar(&d.html)?;
    Ok(nombre)
}

fn traducir_unico(e: rusqlite::Error) -> anyhow::Error {
    match e.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => {
            validacion("Ya existe una plantilla con ese nombre")
        }
        _ => e.into(),
    }
}

pub fn listar(conn: &Connection) -> Result<Vec<ResumenPlantilla>> {
    let mut st = conn.prepare(
        "SELECT p.id, p.nombre, p.actualizada_en,
                (SELECT COUNT(*) FROM facturas f WHERE f.plantilla_id = p.id)
         FROM plantillas_factura p ORDER BY p.nombre COLLATE NOCASE",
    )?;
    let v = st
        .query_map([], |r| {
            Ok(ResumenPlantilla {
                id: r.get(0)?,
                nombre: r.get(1)?,
                actualizada_en: r.get(2)?,
                facturas: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn obtener(conn: &Connection, id: i64) -> Result<Option<PlantillaGuardada>> {
    Ok(conn
        .query_row(
            "SELECT p.id, p.nombre, p.html, p.actualizada_en,
                    (SELECT COUNT(*) FROM facturas f WHERE f.plantilla_id = p.id)
             FROM plantillas_factura p WHERE p.id = ?1",
            [id],
            |r| {
                Ok(PlantillaGuardada {
                    id: r.get(0)?,
                    nombre: r.get(1)?,
                    html: r.get(2)?,
                    actualizada_en: r.get(3)?,
                    facturas: r.get(4)?,
                })
            },
        )
        .optional()?)
}

pub fn crear(conn: &Connection, d: &DatosPlantilla) -> Result<i64> {
    let nombre = validar(d)?;
    conn.execute(
        "INSERT INTO plantillas_factura (nombre, html) VALUES (?1, ?2)",
        params![nombre, d.html],
    )
    .map_err(traducir_unico)?;
    Ok(conn.last_insert_rowid())
}

pub fn actualizar(conn: &Connection, id: i64, d: &DatosPlantilla) -> Result<bool> {
    let nombre = validar(d)?;
    let n = conn
        .execute(
            "UPDATE plantillas_factura
             SET nombre = ?1, html = ?2, actualizada_en = datetime('now', 'localtime')
             WHERE id = ?3",
            params![nombre, d.html, id],
        )
        .map_err(traducir_unico)?;
    Ok(n > 0)
}

/// Borra la plantilla. Las facturas que la usaban pasan a usar la primera que quede.
pub fn borrar(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM plantillas_factura WHERE id = ?1", [id])? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avisos_de_marcadores() {
        let (_, a) =
            revisar("{{#lineas}}{{linea.concepto}}{{/lineas}}{{total}}{{inventado}}").unwrap();
        assert_eq!(a.len(), 1);
        assert!(a[0].contains("inventado"));
        let (_, a) = revisar("{{linea.concepto}}").unwrap();
        assert!(a.iter().any(|x| x.contains("solo funcionan dentro")));
        assert!(revisar("{{#lineas}}").is_err());
    }
}
