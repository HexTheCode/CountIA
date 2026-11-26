//! Motor de clasificación por reglas.
//!
//! Las reglas activas se evalúan por prioridad (mayor primero; a igualdad, la más antigua) y
//! gana la primera que coincide. Si ninguna coincide, el movimiento queda "Sin clasificar"
//! (`categoria_id = NULL`).
//!
//! Las comparaciones se hacen sobre el concepto normalizado (mayúsculas, sin tildes, espacios
//! colapsados), de modo que "Tráfico" y "TRAFICO" coinciden. Las expresiones regulares no
//! distinguen mayúsculas.
//!
//! Los movimientos clasificados a mano (`origen_categoria = 'manual'`) nunca se tocan al
//! reaplicar las reglas.

use crate::texto::{normalizar, quitar_tildes};
use crate::web::error::validacion;
use anyhow::Result;
use regex::{Regex, RegexBuilder};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TipoPatron {
    Contiene,
    Empieza,
    Regex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Signo {
    Ambos,
    Ingreso,
    Gasto,
}

impl TipoPatron {
    fn texto(self) -> &'static str {
        match self {
            Self::Contiene => "contiene",
            Self::Empieza => "empieza",
            Self::Regex => "regex",
        }
    }
    fn desde(s: &str) -> Self {
        match s {
            "empieza" => Self::Empieza,
            "regex" => Self::Regex,
            _ => Self::Contiene,
        }
    }
}

impl Signo {
    fn texto(self) -> &'static str {
        match self {
            Self::Ambos => "ambos",
            Self::Ingreso => "ingreso",
            Self::Gasto => "gasto",
        }
    }
    fn desde(s: &str) -> Self {
        match s {
            "ingreso" => Self::Ingreso,
            "gasto" => Self::Gasto,
            _ => Self::Ambos,
        }
    }
    fn admite(self, importe: i64) -> bool {
        match self {
            Self::Ambos => true,
            Self::Ingreso => importe > 0,
            Self::Gasto => importe < 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regla {
    #[serde(default)]
    pub id: i64,
    pub tipo: TipoPatron,
    pub patron: String,
    pub signo: Signo,
    pub categoria_id: i64,
    pub prioridad: i64,
    pub activa: bool,
}

enum Comparador {
    Texto(String),
    Regex(Regex),
}

pub struct Motor {
    reglas: Vec<(Regla, Comparador)>,
}

/// Compila una expresión regular de regla (sin distinguir mayúsculas, sin tildes).
pub fn compilar_regex(patron: &str) -> Result<Regex, String> {
    RegexBuilder::new(&quitar_tildes(patron))
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
        .map_err(|e| format!("expresión regular no válida: {e}"))
}

/// Comprueba que un patrón es utilizable.
pub fn validar(tipo: TipoPatron, patron: &str) -> Result<(), String> {
    if patron.trim().is_empty() {
        return Err("el patrón no puede estar vacío".into());
    }
    if tipo == TipoPatron::Regex {
        compilar_regex(patron)?;
    }
    Ok(())
}

impl Motor {
    /// Prepara las reglas activas. Las reglas con un patrón no válido se descartan (se
    /// validan al guardarlas, así que solo podría pasar con una BD editada a mano).
    pub fn nuevo(reglas: Vec<Regla>) -> Self {
        let mut v: Vec<(Regla, Comparador)> = reglas
            .into_iter()
            .filter(|r| r.activa)
            .filter_map(|r| {
                let c = match r.tipo {
                    TipoPatron::Regex => match compilar_regex(&r.patron) {
                        Ok(re) => Comparador::Regex(re),
                        Err(e) => {
                            tracing::warn!("regla {} descartada: {e}", r.id);
                            return None;
                        }
                    },
                    _ => {
                        let p = normalizar(&r.patron);
                        if p.is_empty() {
                            return None;
                        }
                        Comparador::Texto(p)
                    }
                };
                Some((r, c))
            })
            .collect();
        v.sort_by(|(a, _), (b, _)| b.prioridad.cmp(&a.prioridad).then(a.id.cmp(&b.id)));
        Self { reglas: v }
    }

    pub fn cargar(conn: &Connection) -> Result<Self> {
        Ok(Self::nuevo(listar(conn)?))
    }

    /// Devuelve `(categoria_id, regla_id)` de la primera regla que coincide.
    /// `concepto_norm` debe venir normalizado con [`normalizar`].
    pub fn clasificar(&self, concepto_norm: &str, importe: i64) -> Option<(i64, i64)> {
        self.reglas
            .iter()
            .find(|(r, c)| {
                r.signo.admite(importe)
                    && match (r.tipo, c) {
                        (TipoPatron::Contiene, Comparador::Texto(p)) => concepto_norm.contains(p),
                        (TipoPatron::Empieza, Comparador::Texto(p)) => concepto_norm.starts_with(p),
                        (_, Comparador::Regex(re)) => re.is_match(concepto_norm),
                        _ => false,
                    }
            })
            .map(|(r, _)| (r.categoria_id, r.id))
    }
}

// ---------------------------------------------------------------------------------------------
// Persistencia
// ---------------------------------------------------------------------------------------------

pub fn listar(conn: &Connection) -> Result<Vec<Regla>> {
    let mut st = conn.prepare(
        "SELECT id, tipo, patron, signo, categoria_id, prioridad, activa FROM reglas
         ORDER BY prioridad DESC, id",
    )?;
    let v = st
        .query_map([], |r| {
            Ok(Regla {
                id: r.get(0)?,
                tipo: TipoPatron::desde(&r.get::<_, String>(1)?),
                patron: r.get(2)?,
                signo: Signo::desde(&r.get::<_, String>(3)?),
                categoria_id: r.get(4)?,
                prioridad: r.get(5)?,
                activa: r.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(v)
}

fn comprobar(conn: &Connection, r: &Regla) -> Result<()> {
    validar(r.tipo, &r.patron).map_err(validacion)?;
    let existe: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM categorias WHERE id = ?1)",
        [r.categoria_id],
        |f| f.get(0),
    )?;
    if !existe {
        return Err(validacion("la categoría indicada no existe"));
    }
    Ok(())
}

pub fn crear(conn: &Connection, r: &Regla) -> Result<i64> {
    comprobar(conn, r)?;
    conn.execute(
        "INSERT INTO reglas (tipo, patron, signo, categoria_id, prioridad, activa)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            r.tipo.texto(),
            r.patron.trim(),
            r.signo.texto(),
            r.categoria_id,
            r.prioridad,
            r.activa
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn actualizar(conn: &Connection, id: i64, r: &Regla) -> Result<bool> {
    comprobar(conn, r)?;
    let n = conn.execute(
        "UPDATE reglas SET tipo = ?1, patron = ?2, signo = ?3, categoria_id = ?4,
                prioridad = ?5, activa = ?6
         WHERE id = ?7",
        params![
            r.tipo.texto(),
            r.patron.trim(),
            r.signo.texto(),
            r.categoria_id,
            r.prioridad,
            r.activa,
            id
        ],
    )?;
    Ok(n > 0)
}

pub fn borrar(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM reglas WHERE id = ?1", [id])? > 0)
}

/// Vuelve a clasificar los movimientos que no se han clasificado a mano.
/// Devuelve cuántos han cambiado de categoría.
pub fn reaplicar(conn: &mut Connection) -> Result<usize> {
    let motor = Motor::cargar(conn)?;
    let tx = conn.transaction()?;
    let mut cambiados = 0;
    {
        let mut sel = tx.prepare(
            "SELECT id, concepto_norm, importe_cent, categoria_id, regla_id FROM movimientos
             WHERE origen_categoria = 'auto'",
        )?;
        let mut upd =
            tx.prepare("UPDATE movimientos SET categoria_id = ?1, regla_id = ?2 WHERE id = ?3")?;
        let filas = sel
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, concepto, importe, cat, regla) in filas {
            let nuevo = motor.clasificar(&concepto, importe);
            let (ncat, nregla) = (nuevo.map(|x| x.0), nuevo.map(|x| x.1));
            if (ncat, nregla) != (cat, regla) {
                upd.execute(params![ncat, nregla, id])?;
                if ncat != cat {
                    cambiados += 1;
                }
            }
        }
    }
    tx.commit()?;
    tracing::info!("reglas reaplicadas: {cambiados} movimientos cambian de categoría");
    Ok(cambiados)
}

/// Asigna a mano la categoría de un movimiento (`None` = "Sin clasificar" a mano).
/// La asignación manual tiene prioridad sobre las reglas y no se pierde al reaplicarlas.
pub fn clasificar_a_mano(conn: &Connection, mov_id: i64, categoria: Option<i64>) -> Result<bool> {
    let n = conn.execute(
        "UPDATE movimientos SET categoria_id = ?1, regla_id = NULL, origen_categoria = 'manual'
         WHERE id = ?2",
        params![categoria, mov_id],
    )?;
    Ok(n > 0)
}

/// Devuelve un movimiento a la clasificación automática y le aplica las reglas.
pub fn volver_a_automatico(conn: &Connection, mov_id: i64) -> Result<bool> {
    let fila: Option<(String, i64)> = conn
        .query_row(
            "SELECT concepto_norm, importe_cent FROM movimientos WHERE id = ?1",
            [mov_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((concepto, importe)) = fila else {
        return Ok(false);
    };
    let c = Motor::cargar(conn)?.clasificar(&concepto, importe);
    conn.execute(
        "UPDATE movimientos SET categoria_id = ?1, regla_id = ?2, origen_categoria = 'auto'
         WHERE id = ?3",
        params![c.map(|x| x.0), c.map(|x| x.1), mov_id],
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regla(id: i64, tipo: TipoPatron, patron: &str, signo: Signo, cat: i64, prio: i64) -> Regla {
        Regla {
            id,
            tipo,
            patron: patron.into(),
            signo,
            categoria_id: cat,
            prioridad: prio,
            activa: true,
        }
    }

    fn clasif(m: &Motor, concepto: &str, importe: i64) -> Option<i64> {
        m.clasificar(&normalizar(concepto), importe).map(|x| x.0)
    }

    #[test]
    fn prioridad_y_desempate() {
        use Signo::Ambos;
        use TipoPatron::Contiene;
        let m = Motor::nuevo(vec![
            regla(1, Contiene, "BIZUM", Ambos, 10, 50),
            regla(2, Contiene, "DGT", Ambos, 20, 100),
            regla(3, Contiene, "BIZUM", Ambos, 30, 50),
        ]);
        assert_eq!(clasif(&m, "BIZUM PAGO TASA DGT", -10), Some(20));
        assert_eq!(clasif(&m, "bizum de ana", 10), Some(10));
        assert_eq!(clasif(&m, "NADA", 10), None);
    }

    #[test]
    fn tipos_signo_y_tildes() {
        use Signo::*;
        use TipoPatron::*;
        let m = Motor::nuevo(vec![
            regla(1, Empieza, "transf", Ingreso, 1, 10),
            regla(2, Empieza, "TRANSF", Gasto, 2, 10),
            regla(3, Contiene, "Tráfico", Ambos, 3, 10),
            regla(4, Regex, r"^recibo\s+\d{3}$", Ambos, 4, 10),
            regla(5, Regex, r"camión", Ambos, 5, 10),
        ]);
        assert_eq!(clasif(&m, "Transferencia de Ana", 100), Some(1));
        assert_eq!(clasif(&m, "TRANSFERENCIA A PEPE", -100), Some(2));
        assert_eq!(clasif(&m, "PAGO TRANSFERENCIA", 100), None);
        assert_eq!(clasif(&m, "JEFATURA DE TRAFICO", -5), Some(3));
        assert_eq!(clasif(&m, "Recibo 123", -5), Some(4));
        assert_eq!(clasif(&m, "Recibo 1234", -5), None);
        assert_eq!(clasif(&m, "REPARACION CAMION", -5), Some(5));
        // Importe 0: solo reglas "ambos".
        assert_eq!(clasif(&m, "TRANSFERENCIA", 0), None);
    }

    #[test]
    fn inactivas_y_no_validas() {
        let mut r = regla(1, TipoPatron::Contiene, "X", Signo::Ambos, 1, 1);
        r.activa = false;
        let m = Motor::nuevo(vec![
            r,
            regla(2, TipoPatron::Regex, "(", Signo::Ambos, 2, 1),
        ]);
        assert_eq!(clasif(&m, "X", 1), None);
        assert!(validar(TipoPatron::Regex, "(").is_err());
        assert!(validar(TipoPatron::Contiene, "  ").is_err());
        assert!(validar(TipoPatron::Regex, r"\d+").is_ok());
    }
}
