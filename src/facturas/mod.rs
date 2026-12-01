//! Facturas emitidas, hechas a partir de plantillas HTML.
//!
//! - [`motor`]: la sintaxis de las plantillas (`{{marcador}}`, `{{#lineas}}…{{/lineas}}`).
//! - [`plantillas`]: alta, baja y edición de plantillas, y la lista de marcadores disponibles.
//! - Este módulo: datos del emisor, facturas, numeración, cálculo de totales y el HTML final.
//!
//! Todo el dinero va en céntimos (`i64`) y las cantidades en centésimas (`150` = 1,5 horas). Los
//! redondeos se hacen al céntimo más cercano (los medios, hacia fuera) con enteros.

pub mod motor;
pub mod plantillas;

use crate::web::error::validacion;
use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use motor::{Contexto, Plantilla, Valor};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Máximo de líneas por factura.
pub const MAX_LINEAS: usize = 200;
/// Límite de cantidades y precios (evita desbordes al multiplicar).
const MAX_CANTIDAD: i64 = 100_000_000; // 1.000.000,00 unidades
const MAX_PRECIO: i64 = 100_000_000_000; // 1.000 millones de euros

// --- Emisor ---------------------------------------------------------------------------------

/// Datos de quien emite las facturas (se guardan una vez y se copian en cada factura).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Emisor {
    pub nombre: String,
    pub nif: String,
    pub direccion: String,
    pub email: String,
    pub telefono: String,
    pub iban: String,
    /// Serie por defecto de las facturas nuevas (p. ej. `F`).
    pub serie: String,
}

pub fn emisor(conn: &Connection) -> Result<Emisor> {
    let json: Option<String> = conn
        .query_row(
            "SELECT datos FROM facturacion_emisor WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(json
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_else(|| Emisor {
            serie: "F".into(),
            ..Emisor::default()
        }))
}

pub fn guardar_emisor(conn: &Connection, e: &Emisor) -> Result<()> {
    let mut e = limpiar_emisor(e);
    if e.serie.is_empty() {
        e.serie = "F".into();
    }
    validar_serie(&e.serie)?;
    texto_max(&e.nombre, 200, "El nombre")?;
    texto_max(&e.direccion, 500, "La dirección")?;
    conn.execute(
        "INSERT INTO facturacion_emisor (id, datos) VALUES (1, ?1)
         ON CONFLICT(id) DO UPDATE SET datos = excluded.datos",
        [serde_json::to_string(&e)?],
    )?;
    Ok(())
}

fn limpiar_emisor(e: &Emisor) -> Emisor {
    Emisor {
        nombre: e.nombre.trim().into(),
        nif: e.nif.trim().to_uppercase(),
        direccion: e.direccion.trim().into(),
        email: e.email.trim().into(),
        telefono: e.telefono.trim().into(),
        iban: e.iban.trim().to_uppercase(),
        serie: e.serie.trim().to_uppercase(),
    }
}

fn validar_serie(serie: &str) -> Result<()> {
    let ok = !serie.is_empty()
        && serie.chars().count() <= 10
        && serie
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/');
    if ok {
        Ok(())
    } else {
        Err(validacion(
            "La serie debe tener entre 1 y 10 letras o números (sin tildes ni espacios)",
        ))
    }
}

fn texto_max(s: &str, max: usize, que: &str) -> Result<()> {
    if s.chars().count() > max {
        return Err(validacion(format!(
            "{que} es demasiado largo (máximo {max} letras)"
        )));
    }
    Ok(())
}

// --- Facturas -------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Linea {
    pub concepto: String,
    /// Centésimas: `100` = 1 unidad, `150` = 1,5.
    pub cantidad: i64,
    pub precio_cent: i64,
    /// Porcentaje entero de IVA (21, 10, 4, 0…).
    #[serde(default)]
    pub iva_pct: i64,
}

/// Lo que envía la interfaz al crear o modificar una factura.
#[derive(Debug, Clone, Deserialize)]
pub struct DatosFactura {
    /// Serie; si falta se usa la del emisor.
    #[serde(default)]
    pub serie: Option<String>,
    pub fecha: String,
    #[serde(default)]
    pub vencimiento: Option<String>,
    #[serde(default)]
    pub plantilla_id: Option<i64>,
    pub cliente_nombre: String,
    #[serde(default)]
    pub cliente_nif: String,
    #[serde(default)]
    pub cliente_direccion: String,
    #[serde(default)]
    pub cliente_email: String,
    /// Retención de IRPF en porcentaje entero (0 si no hay).
    #[serde(default)]
    pub irpf_pct: i64,
    #[serde(default)]
    pub notas: String,
    pub lineas: Vec<Linea>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TipoIva {
    pub iva_pct: i64,
    pub base_cent: i64,
    pub cuota_cent: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Totales {
    /// Importe (sin IVA) de cada línea, en el mismo orden.
    pub lineas_cent: Vec<i64>,
    pub base_cent: i64,
    pub iva_cent: i64,
    pub irpf_cent: i64,
    pub total_cent: i64,
    pub desglose_iva: Vec<TipoIva>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Factura {
    pub id: i64,
    /// Número visible: serie, año y número correlativo (`F2026-0007`).
    pub numero: String,
    pub serie: String,
    pub anio: i64,
    pub correlativo: i64,
    pub fecha: String,
    pub vencimiento: Option<String>,
    pub plantilla_id: Option<i64>,
    pub emisor: Emisor,
    pub cliente_nombre: String,
    pub cliente_nif: String,
    pub cliente_direccion: String,
    pub cliente_email: String,
    pub irpf_pct: i64,
    pub notas: String,
    pub lineas: Vec<Linea>,
    pub totales: Totales,
}

/// Fila del listado.
#[derive(Debug, Clone, Serialize)]
pub struct ResumenFactura {
    pub id: i64,
    pub numero: String,
    pub fecha: String,
    pub cliente_nombre: String,
    pub base_cent: i64,
    pub total_cent: i64,
}

pub fn numero_visible(serie: &str, anio: i64, correlativo: i64) -> String {
    format!("{serie}{anio}-{correlativo:04}")
}

/// División entera redondeando al más cercano (los medios, hacia fuera del cero).
fn dividir(a: i128, b: i128) -> i128 {
    let q = a / b;
    let r = a % b;
    if 2 * r.abs() >= b.abs() {
        q + a.signum() * b.signum()
    } else {
        q
    }
}

/// Importe de una línea, IVA por tipo, retención y total.
///
/// La cuota de IVA se calcula sobre la suma de bases de cada tipo (no línea a línea), como se
/// hace en las facturas españolas; la retención se aplica sobre la base total.
pub fn calcular(lineas: &[Linea], irpf_pct: i64) -> Totales {
    let lineas_cent: Vec<i64> = lineas
        .iter()
        .map(|l| dividir(l.cantidad as i128 * l.precio_cent as i128, 100) as i64)
        .collect();
    let mut por_tipo: BTreeMap<i64, i64> = BTreeMap::new();
    for (l, imp) in lineas.iter().zip(&lineas_cent) {
        *por_tipo.entry(l.iva_pct).or_default() += imp;
    }
    let desglose_iva: Vec<TipoIva> = por_tipo
        .into_iter()
        .rev()
        .map(|(iva_pct, base_cent)| TipoIva {
            iva_pct,
            base_cent,
            cuota_cent: dividir(base_cent as i128 * iva_pct as i128, 100) as i64,
        })
        .collect();
    let base_cent: i64 = lineas_cent.iter().sum();
    let iva_cent: i64 = desglose_iva.iter().map(|t| t.cuota_cent).sum();
    let irpf_cent = dividir(base_cent as i128 * irpf_pct as i128, 100) as i64;
    Totales {
        lineas_cent,
        base_cent,
        iva_cent,
        irpf_cent,
        total_cent: base_cent + iva_cent - irpf_cent,
        desglose_iva,
    }
}

fn fecha_valida(s: &str, que: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| validacion(format!("{que} no es válida")))
}

/// Datos ya comprobados y limpios.
struct Validada {
    serie: Option<String>,
    fecha: NaiveDate,
    vencimiento: Option<String>,
    d: DatosFactura,
}

fn validar(conn: &Connection, d: &DatosFactura) -> Result<Validada> {
    let fecha = fecha_valida(&d.fecha, "La fecha de la factura")?;
    let vencimiento = match d.vencimiento.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(v) => {
            let v = fecha_valida(v, "La fecha de vencimiento")?;
            if v < fecha {
                return Err(validacion(
                    "El vencimiento no puede ser anterior a la fecha de la factura",
                ));
            }
            Some(v.format("%Y-%m-%d").to_string())
        }
    };
    let serie = match d.serie.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(s) => {
            let s = s.to_uppercase();
            validar_serie(&s)?;
            Some(s)
        }
    };
    let cliente = d.cliente_nombre.trim();
    if cliente.is_empty() {
        return Err(validacion("Falta el nombre del cliente"));
    }
    texto_max(cliente, 200, "El nombre del cliente")?;
    texto_max(&d.cliente_direccion, 500, "La dirección del cliente")?;
    texto_max(&d.notas, 2000, "El texto de las notas")?;
    if !(0..=100).contains(&d.irpf_pct) {
        return Err(validacion(
            "La retención de IRPF debe estar entre 0 y 100 %",
        ));
    }
    if d.lineas.is_empty() {
        return Err(validacion("La factura necesita al menos una línea"));
    }
    if d.lineas.len() > MAX_LINEAS {
        return Err(validacion(format!(
            "Demasiadas líneas (máximo {MAX_LINEAS})"
        )));
    }
    let mut lineas = Vec::with_capacity(d.lineas.len());
    for (i, l) in d.lineas.iter().enumerate() {
        let n = i + 1;
        let concepto = l.concepto.trim();
        if concepto.is_empty() {
            return Err(validacion(format!("La línea {n} no tiene concepto")));
        }
        texto_max(concepto, 500, &format!("El concepto de la línea {n}"))?;
        if l.cantidad.abs() > MAX_CANTIDAD || l.precio_cent.abs() > MAX_PRECIO {
            return Err(validacion(format!(
                "La cantidad o el precio de la línea {n} son demasiado grandes"
            )));
        }
        if !(0..=100).contains(&l.iva_pct) {
            return Err(validacion(format!(
                "El IVA de la línea {n} debe estar entre 0 y 100 %"
            )));
        }
        lineas.push(Linea {
            concepto: concepto.into(),
            ..l.clone()
        });
    }
    if let Some(p) = d.plantilla_id {
        let existe: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM plantillas_factura WHERE id = ?1)",
            [p],
            |r| r.get(0),
        )?;
        if !existe {
            return Err(validacion("La plantilla elegida ya no existe"));
        }
    }
    Ok(Validada {
        serie,
        fecha,
        vencimiento,
        d: DatosFactura {
            cliente_nombre: cliente.into(),
            cliente_nif: d.cliente_nif.trim().to_uppercase(),
            cliente_direccion: d.cliente_direccion.trim().into(),
            cliente_email: d.cliente_email.trim().into(),
            notas: d.notas.trim().into(),
            lineas,
            ..d.clone()
        },
    })
}

/// Siguiente número correlativo de una serie en un año.
pub fn siguiente_correlativo(conn: &Connection, serie: &str, anio: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(correlativo), 0) + 1 FROM facturas WHERE serie = ?1 AND anio = ?2",
        params![serie, anio],
        |r| r.get(0),
    )?)
}

/// Número que recibiría una factura nueva (para mostrarlo antes de guardar).
pub fn siguiente_numero(conn: &Connection, serie: Option<&str>, fecha: &str) -> Result<String> {
    let anio = fecha_valida(fecha, "La fecha")?.year() as i64;
    let serie = match serie.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s.to_uppercase(),
        None => emisor(conn)?.serie,
    };
    validar_serie(&serie)?;
    Ok(numero_visible(
        &serie,
        anio,
        siguiente_correlativo(conn, &serie, anio)?,
    ))
}

fn guardar_lineas(tx: &Transaction, id: i64, lineas: &[Linea]) -> Result<()> {
    tx.execute("DELETE FROM factura_lineas WHERE factura_id = ?1", [id])?;
    let mut st = tx.prepare(
        "INSERT INTO factura_lineas (factura_id, orden, concepto, cantidad, precio_cent, iva_pct)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (i, l) in lineas.iter().enumerate() {
        st.execute(params![
            id,
            i as i64,
            l.concepto,
            l.cantidad,
            l.precio_cent,
            l.iva_pct
        ])?;
    }
    Ok(())
}

/// Crea una factura con el siguiente número de su serie y año. Devuelve su id.
pub fn crear(conn: &mut Connection, d: &DatosFactura) -> Result<i64> {
    let tx = conn.transaction()?;
    let v = validar(&tx, d)?;
    let emisor = emisor(&tx)?;
    let serie = v.serie.clone().unwrap_or_else(|| emisor.serie.clone());
    let anio = v.fecha.year() as i64;
    let correlativo = siguiente_correlativo(&tx, &serie, anio)?;
    let t = calcular(&v.d.lineas, v.d.irpf_pct);
    tx.execute(
        "INSERT INTO facturas (serie, anio, correlativo, fecha, vencimiento, plantilla_id, emisor,
            cliente_nombre, cliente_nif, cliente_direccion, cliente_email, irpf_pct, notas,
            base_cent, iva_cent, irpf_cent, total_cent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            serie,
            anio,
            correlativo,
            v.fecha.format("%Y-%m-%d").to_string(),
            v.vencimiento,
            v.d.plantilla_id,
            serde_json::to_string(&emisor)?,
            v.d.cliente_nombre,
            v.d.cliente_nif,
            v.d.cliente_direccion,
            v.d.cliente_email,
            v.d.irpf_pct,
            v.d.notas,
            t.base_cent,
            t.iva_cent,
            t.irpf_cent,
            t.total_cent,
        ],
    )?;
    let id = tx.last_insert_rowid();
    guardar_lineas(&tx, id, &v.d.lineas)?;
    tx.commit()?;
    Ok(id)
}

/// Modifica una factura. Conserva su número salvo que cambie de serie o de año, en cuyo caso
/// recibe el siguiente de la nueva serie y año. Los datos del emisor se actualizan a los
/// actuales.
pub fn actualizar(conn: &mut Connection, id: i64, d: &DatosFactura) -> Result<bool> {
    let tx = conn.transaction()?;
    let actual: Option<(String, i64, i64)> = tx
        .query_row(
            "SELECT serie, anio, correlativo FROM facturas WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((serie_antes, anio_antes, correlativo_antes)) = actual else {
        return Ok(false);
    };
    let v = validar(&tx, d)?;
    let emisor = emisor(&tx)?;
    let serie = v.serie.clone().unwrap_or(serie_antes.clone());
    let anio = v.fecha.year() as i64;
    let correlativo = if serie == serie_antes && anio == anio_antes {
        correlativo_antes
    } else {
        siguiente_correlativo(&tx, &serie, anio)?
    };
    let t = calcular(&v.d.lineas, v.d.irpf_pct);
    tx.execute(
        "UPDATE facturas SET serie = ?1, anio = ?2, correlativo = ?3, fecha = ?4, vencimiento = ?5,
            plantilla_id = ?6, emisor = ?7, cliente_nombre = ?8, cliente_nif = ?9,
            cliente_direccion = ?10, cliente_email = ?11, irpf_pct = ?12, notas = ?13,
            base_cent = ?14, iva_cent = ?15, irpf_cent = ?16, total_cent = ?17
         WHERE id = ?18",
        params![
            serie,
            anio,
            correlativo,
            v.fecha.format("%Y-%m-%d").to_string(),
            v.vencimiento,
            v.d.plantilla_id,
            serde_json::to_string(&emisor)?,
            v.d.cliente_nombre,
            v.d.cliente_nif,
            v.d.cliente_direccion,
            v.d.cliente_email,
            v.d.irpf_pct,
            v.d.notas,
            t.base_cent,
            t.iva_cent,
            t.irpf_cent,
            t.total_cent,
            id,
        ],
    )?;
    guardar_lineas(&tx, id, &v.d.lineas)?;
    tx.commit()?;
    Ok(true)
}

pub fn borrar(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM facturas WHERE id = ?1", [id])? > 0)
}

/// Listado (las más recientes primero), con filtro opcional por año.
pub fn listar(conn: &Connection, anio: Option<i64>) -> Result<Vec<ResumenFactura>> {
    let mut st = conn.prepare(
        "SELECT id, serie, anio, correlativo, fecha, cliente_nombre, base_cent, total_cent
         FROM facturas WHERE ?1 IS NULL OR anio = ?1
         ORDER BY fecha DESC, anio DESC, serie, correlativo DESC",
    )?;
    let v = st
        .query_map([anio], |r| {
            Ok(ResumenFactura {
                id: r.get(0)?,
                numero: numero_visible(&r.get::<_, String>(1)?, r.get(2)?, r.get(3)?),
                fecha: r.get(4)?,
                cliente_nombre: r.get(5)?,
                base_cent: r.get(6)?,
                total_cent: r.get(7)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn obtener(conn: &Connection, id: i64) -> Result<Option<Factura>> {
    let fila = conn
        .query_row(
            "SELECT serie, anio, correlativo, fecha, vencimiento, plantilla_id, emisor,
                    cliente_nombre, cliente_nif, cliente_direccion, cliente_email, irpf_pct, notas
             FROM facturas WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    (
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                        r.get::<_, String>(6)?,
                    ),
                    (
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, i64>(11)?,
                        r.get::<_, String>(12)?,
                    ),
                ))
            },
        )
        .optional()?;
    let Some((
        (serie, anio, correlativo, fecha, vencimiento, plantilla_id, emisor),
        (cliente_nombre, cliente_nif, cliente_direccion, cliente_email, irpf_pct, notas),
    )) = fila
    else {
        return Ok(None);
    };
    let mut st = conn.prepare(
        "SELECT concepto, cantidad, precio_cent, iva_pct FROM factura_lineas
         WHERE factura_id = ?1 ORDER BY orden",
    )?;
    let lineas: Vec<Linea> = st
        .query_map([id], |r| {
            Ok(Linea {
                concepto: r.get(0)?,
                cantidad: r.get(1)?,
                precio_cent: r.get(2)?,
                iva_pct: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let totales = calcular(&lineas, irpf_pct);
    Ok(Some(Factura {
        id,
        numero: numero_visible(&serie, anio, correlativo),
        serie,
        anio,
        correlativo,
        fecha,
        vencimiento,
        plantilla_id,
        emisor: serde_json::from_str(&emisor).unwrap_or_default(),
        cliente_nombre,
        cliente_nif,
        cliente_direccion,
        cliente_email,
        irpf_pct,
        notas,
        lineas,
        totales,
    }))
}

// --- Formato y contexto de la plantilla ----------------------------------------------------

/// Céntimos a `1.234,56 €`.
pub fn euros(cent: i64) -> String {
    let signo = if cent < 0 { "-" } else { "" };
    let abs = cent.unsigned_abs();
    format!("{signo}{},{:02} €", miles(abs / 100), abs % 100)
}

fn miles(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Centésimas a texto sin ceros sobrantes: `150` → `1,5`, `100` → `1`.
pub fn cantidad(centesimas: i64) -> String {
    let signo = if centesimas < 0 { "-" } else { "" };
    let abs = centesimas.unsigned_abs();
    let entera = miles(abs / 100);
    match abs % 100 {
        0 => format!("{signo}{entera}"),
        d if d % 10 == 0 => format!("{signo}{entera},{}", d / 10),
        d => format!("{signo}{entera},{d:02}"),
    }
}

/// `2026-11-03` → `03/11/2026`.
pub fn fecha_es(iso: &str) -> String {
    match NaiveDate::parse_from_str(iso, "%Y-%m-%d") {
        Ok(f) => f.format("%d/%m/%Y").to_string(),
        Err(_) => iso.to_string(),
    }
}

/// Valores que ve la plantilla. La lista de nombres está en [`plantillas::MARCADORES`].
pub fn contexto(f: &Factura) -> Contexto {
    let t = &f.totales;
    let mut c = Contexto::new();
    let mut poner = |k: &str, v: String| {
        c.insert(k.to_string(), Valor::Texto(v));
    };
    poner("numero", f.numero.clone());
    poner("serie", f.serie.clone());
    poner("fecha", fecha_es(&f.fecha));
    poner(
        "vencimiento",
        f.vencimiento.as_deref().map(fecha_es).unwrap_or_default(),
    );
    poner("emisor_nombre", f.emisor.nombre.clone());
    poner("emisor_nif", f.emisor.nif.clone());
    poner("emisor_direccion", f.emisor.direccion.clone());
    poner("emisor_email", f.emisor.email.clone());
    poner("emisor_telefono", f.emisor.telefono.clone());
    poner("emisor_iban", f.emisor.iban.clone());
    poner("cliente_nombre", f.cliente_nombre.clone());
    poner("cliente_nif", f.cliente_nif.clone());
    poner("cliente_direccion", f.cliente_direccion.clone());
    poner("cliente_email", f.cliente_email.clone());
    poner("base", euros(t.base_cent));
    poner("iva", euros(t.iva_cent));
    poner("irpf_pct", f.irpf_pct.to_string());
    poner("irpf", euros(t.irpf_cent));
    poner(
        "hay_irpf",
        if f.irpf_pct > 0 { "sí" } else { "" }.to_string(),
    );
    poner("total", euros(t.total_cent));
    poner("notas", f.notas.clone());
    let lineas = f
        .lineas
        .iter()
        .zip(&t.lineas_cent)
        .enumerate()
        .map(|(i, (l, imp))| {
            let mut e = Contexto::new();
            e.insert("linea.n".into(), (i + 1).to_string().into());
            e.insert("linea.concepto".into(), l.concepto.clone().into());
            e.insert("linea.cantidad".into(), cantidad(l.cantidad).into());
            e.insert("linea.precio".into(), euros(l.precio_cent).into());
            e.insert("linea.iva_pct".into(), l.iva_pct.to_string().into());
            e.insert("linea.importe".into(), euros(*imp).into());
            e
        })
        .collect();
    c.insert("lineas".into(), Valor::Lista(lineas));
    let desglose = t
        .desglose_iva
        .iter()
        .map(|d| {
            let mut e = Contexto::new();
            e.insert("iva.tipo".into(), d.iva_pct.to_string().into());
            e.insert("iva.base".into(), euros(d.base_cent).into());
            e.insert("iva.cuota".into(), euros(d.cuota_cent).into());
            e
        })
        .collect();
    c.insert("desglose_iva".into(), Valor::Lista(desglose));
    c
}

/// Factura de ejemplo para la vista previa de las plantillas.
pub fn factura_ejemplo() -> Factura {
    let lineas = vec![
        Linea {
            concepto: "Clase práctica de conducir (45 min)".into(),
            cantidad: 1000,
            precio_cent: 3800,
            iva_pct: 21,
        },
        Linea {
            concepto: "Material didáctico".into(),
            cantidad: 100,
            precio_cent: 2500,
            iva_pct: 4,
        },
        Linea {
            concepto: "Matrícula".into(),
            cantidad: 100,
            precio_cent: 15000,
            iva_pct: 21,
        },
    ];
    let totales = calcular(&lineas, 0);
    Factura {
        id: 0,
        numero: numero_visible("F", 2026, 1),
        serie: "F".into(),
        anio: 2026,
        correlativo: 1,
        fecha: "2026-11-30".into(),
        vencimiento: Some("2026-12-15".into()),
        plantilla_id: None,
        emisor: Emisor {
            nombre: "Autoescuela Ejemplo S.L.".into(),
            nif: "B00000000".into(),
            direccion: "Calle Mayor, 1\n28000 Madrid".into(),
            email: "info@example.com".into(),
            telefono: "900 000 000".into(),
            iban: "ES00 0000 0000 0000 0000 0000".into(),
            serie: "F".into(),
        },
        cliente_nombre: "Ana García Pérez".into(),
        cliente_nif: "00000000T".into(),
        cliente_direccion: "Avenida de la Paz, 10, 2.º B\n28001 Madrid".into(),
        cliente_email: "ana@example.com".into(),
        irpf_pct: 0,
        notas: "Pago por transferencia en 15 días.".into(),
        lineas,
        totales,
    }
}

/// HTML final de una factura. `plantilla_id` elige otra plantilla distinta de la guardada.
/// Si la factura no tiene plantilla (o se borró), se usa la primera que haya.
pub fn html(conn: &Connection, id: i64, plantilla_id: Option<i64>) -> Result<Option<String>> {
    let Some(f) = obtener(conn, id)? else {
        return Ok(None);
    };
    let elegida = plantilla_id.or(f.plantilla_id);
    let mut texto: Option<String> = match elegida {
        Some(p) => conn
            .query_row(
                "SELECT html FROM plantillas_factura WHERE id = ?1",
                [p],
                |r| r.get(0),
            )
            .optional()?,
        None => None,
    };
    if texto.is_none() {
        texto = conn
            .query_row(
                "SELECT html FROM plantillas_factura ORDER BY id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
    }
    let texto = texto.ok_or_else(|| {
        validacion("No hay ninguna plantilla de factura. Crea una en «Plantillas de factura».")
    })?;
    let p = Plantilla::analizar(&texto)
        .map_err(|e| validacion(format!("La plantilla tiene un error: {e}")))?;
    Ok(Some(p.rellenar(&contexto(&f))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(cantidad: i64, precio_cent: i64, iva_pct: i64) -> Linea {
        Linea {
            concepto: "x".into(),
            cantidad,
            precio_cent,
            iva_pct,
        }
    }

    #[test]
    fn redondeo() {
        assert_eq!(dividir(250, 100), 3);
        assert_eq!(dividir(249, 100), 2);
        assert_eq!(dividir(-250, 100), -3);
        assert_eq!(dividir(-249, 100), -2);
    }

    #[test]
    fn totales_con_varios_iva_e_irpf() {
        // 1,5 × 33,33 = 49,995 → 50,00; 10 × 38,00 = 380,00; 1 × 25,00 al 4 %.
        let t = calcular(&[l(150, 3333, 21), l(1000, 3800, 21), l(100, 2500, 4)], 15);
        assert_eq!(t.lineas_cent, vec![5000, 38000, 2500]);
        assert_eq!(t.base_cent, 45500);
        assert_eq!(
            t.desglose_iva,
            vec![
                TipoIva {
                    iva_pct: 21,
                    base_cent: 43000,
                    cuota_cent: 9030
                },
                TipoIva {
                    iva_pct: 4,
                    base_cent: 2500,
                    cuota_cent: 100
                },
            ]
        );
        assert_eq!(t.iva_cent, 9130);
        assert_eq!(t.irpf_cent, 6825);
        assert_eq!(t.total_cent, 45500 + 9130 - 6825);
    }

    #[test]
    fn formatos() {
        assert_eq!(euros(123456789), "1.234.567,89 €");
        assert_eq!(euros(-5), "-0,05 €");
        assert_eq!(cantidad(150), "1,5");
        assert_eq!(cantidad(100), "1");
        assert_eq!(cantidad(1025), "10,25");
        assert_eq!(fecha_es("2026-03-07"), "07/03/2026");
        assert_eq!(numero_visible("F", 2026, 7), "F2026-0007");
    }
}
