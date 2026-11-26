//! Lectura de extractos XML.
//!
//! No hay un formato XML único entre bancos, así que la lectura es genérica:
//! 1. Se recorre el documento y, para cada elemento con hijos, se recogen todas sus hojas
//!    (texto y atributos) con su ruta relativa (`BookgDt/Dt`, `@fecha`…).
//! 2. Se elige como "movimiento" el elemento más repetido cuyas hojas permiten localizar
//!    fecha e importe (por nombre: `Fecha`, `Importe`, `Amt`, `BookgDt/Dt`…).
//!    Esto cubre XML sencillos y también CAMT.053 (ISO 20022).
//! 3. Un perfil puede fijar el elemento y las rutas de cada campo.

use super::dinero::{Decimal, parsear_importe};
use super::fecha::parsear_fecha;
use super::perfil::{ConfigPerfil, ConfigXml};
use super::{ErrorFila, Movimiento, Parseo};
use crate::texto::normalizar_min;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

type Hojas = Vec<(String, String)>;

#[derive(Debug)]
struct Registro {
    nombre: String,
    hojas: Hojas,
}

const FECHA: &[&str] = &[
    "fecha",
    "fechaoperacion",
    "fecha_operacion",
    "fechacontable",
    "fecha_contable",
    "date",
    "bookgdt/dt",
    "bookgdt/dttm",
    "fechavalor",
    "fecha_valor",
    "valdt/dt",
];
const CONCEPTO: &[&str] = &[
    "concepto",
    "descripcion",
    "description",
    "detalle",
    "ustrd",
    "addtlntryinf",
    "addtltxinf",
    "observaciones",
];
const IMPORTE: &[&str] = &["importe", "cantidad", "amount", "amt", "monto"];
const SALDO: &[&str] = &["saldo", "balance", "saldocontable", "saldo_contable"];
const SIGNO: &[&str] = &["cdtdbtind", "signo", "debehaber", "debe_haber"];

/// Rutas elegidas para cada campo dentro del registro.
#[derive(Debug, Clone)]
struct Mapa {
    fecha: String,
    concepto: Option<String>,
    importe: String,
    saldo: Option<String>,
    signo: Option<String>,
}

pub fn analizar(texto: &str, cfg: &ConfigPerfil) -> Result<Parseo, String> {
    let registros = recorrer(texto)?;
    let (nombre, mapa) = elegir_registro(&registros, &cfg.xml)
        .ok_or("no se han encontrado movimientos con fecha e importe en el XML")?;

    let decimal: Decimal = cfg.decimal.into();
    let mut parseo = Parseo::default();
    for (i, r) in registros.iter().filter(|r| r.nombre == nombre).enumerate() {
        let fila = i + 1;
        match leer_registro(r, &mapa, decimal, &cfg.formatos_fecha) {
            Ok(Some(m)) => parseo.movimientos.push(Movimiento { fila, ..m }),
            Ok(None) => parseo.ignoradas += 1,
            Err(motivo) => parseo.errores.push(ErrorFila {
                fila,
                motivo,
                contenido: resumen(&r.hojas),
            }),
        }
    }
    Ok(parseo)
}

fn leer_registro(
    r: &Registro,
    mapa: &Mapa,
    decimal: Decimal,
    formatos: &[String],
) -> Result<Option<Movimiento>, String> {
    let texto_fecha = valor(&r.hojas, &mapa.fecha).unwrap_or("");
    let texto_importe = valor(&r.hojas, &mapa.importe).unwrap_or("");
    if texto_fecha.is_empty() && texto_importe.is_empty() {
        return Ok(None);
    }
    let fecha = parsear_fecha(texto_fecha, formatos)
        .ok_or_else(|| format!("fecha no válida: «{texto_fecha}»"))?;
    let mut importe = parsear_importe(texto_importe, decimal)?;
    if let Some(s) = mapa.signo.as_deref().and_then(|p| valor(&r.hojas, p)) {
        importe = match normalizar_min(s).as_str() {
            "dbit" | "d" | "debe" | "cargo" | "-" => -importe.abs(),
            "crdt" | "c" | "h" | "haber" | "abono" | "+" => importe.abs(),
            otro => return Err(format!("indicador de signo desconocido: «{otro}»")),
        };
    }
    let saldo = match mapa.saldo.as_deref().and_then(|p| valor(&r.hojas, p)) {
        None | Some("") => None,
        Some(t) => Some(parsear_importe(t, decimal).map_err(|e| format!("saldo: {e}"))?),
    };
    let concepto = mapa
        .concepto
        .as_deref()
        .map(|p| todos(&r.hojas, p).join(" "))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "(sin concepto)".into());
    Ok(Some(Movimiento {
        fila: 0,
        fecha,
        concepto: concepto.split_whitespace().collect::<Vec<_>>().join(" "),
        importe_cent: importe,
        saldo_cent: saldo,
        huella: String::new(),
    }))
}

/// Elige el tipo de elemento que representa un movimiento y las rutas de sus campos.
fn elegir_registro(registros: &[Registro], cfg: &ConfigXml) -> Option<(String, Mapa)> {
    let mut grupos: HashMap<&str, Vec<&Registro>> = HashMap::new();
    for r in registros {
        if cfg
            .registro
            .as_deref()
            .is_none_or(|n| n.eq_ignore_ascii_case(&r.nombre))
        {
            grupos.entry(&r.nombre).or_default().push(r);
        }
    }
    let mut candidatos: Vec<(usize, usize, String, Mapa)> = grupos
        .into_iter()
        .filter_map(|(nombre, rs)| {
            // El mapa se deduce del primer registro que lo permita.
            let mapa = rs.iter().find_map(|r| mapear(&r.hojas, cfg))?;
            let hojas = rs[0].hojas.len();
            Some((rs.len(), hojas, nombre.to_string(), mapa))
        })
        .collect();
    // Más repeticiones primero; a igualdad, el elemento más específico (menos hojas).
    candidatos.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    candidatos.into_iter().next().map(|(_, _, n, m)| (n, m))
}

fn mapear(hojas: &Hojas, cfg: &ConfigXml) -> Option<Mapa> {
    let elegir = |fijo: &Option<String>, sinonimos: &[&str]| -> Option<String> {
        match fijo {
            Some(ruta) => hojas
                .iter()
                .find(|(k, _)| coincide(k, &ruta.to_lowercase()))
                .map(|(k, _)| k.clone()),
            None => sinonimos.iter().find_map(|s| {
                hojas
                    .iter()
                    .find(|(k, _)| coincide(k, s))
                    .map(|(k, _)| k.clone())
            }),
        }
    };
    Some(Mapa {
        fecha: elegir(&cfg.fecha, FECHA)?,
        importe: elegir(&cfg.importe, IMPORTE)?,
        concepto: elegir(&cfg.concepto, CONCEPTO),
        saldo: elegir(&cfg.saldo, SALDO),
        signo: elegir(&cfg.signo, SIGNO),
    })
}

/// `ruta` (p. ej. `NtryDtls/TxDtls/RmtInf/Ustrd`) coincide con `patron` (`ustrd`) si es igual
/// o termina en `/patron`, sin distinguir mayúsculas ni la `@` de los atributos.
fn coincide(ruta: &str, patron: &str) -> bool {
    let r = ruta.to_lowercase().replace('@', "");
    r == patron || r.ends_with(&format!("/{patron}"))
}

fn valor<'a>(hojas: &'a Hojas, ruta: &str) -> Option<&'a str> {
    hojas
        .iter()
        .find(|(k, _)| k == ruta)
        .map(|(_, v)| v.as_str())
}

fn todos<'a>(hojas: &'a Hojas, ruta: &str) -> Vec<&'a str> {
    hojas
        .iter()
        .filter(|(k, v)| k == ruta && !v.is_empty())
        .map(|(_, v)| v.as_str())
        .collect()
}

fn resumen(hojas: &Hojas) -> String {
    let s = hojas
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");
    if s.chars().count() > 300 {
        s.chars().take(300).collect::<String>() + "…"
    } else {
        s
    }
}

// ---------------------------------------------------------------------------------------------
// Recorrido del documento
// ---------------------------------------------------------------------------------------------

struct Nodo {
    nombre: String,
    hojas: Hojas,
    hijos: usize,
    texto: String,
}

fn recorrer(texto: &str) -> Result<Vec<Registro>, String> {
    let mut lector = Reader::from_str(texto);
    let mut pila: Vec<Nodo> = Vec::new();
    let mut registros = Vec::new();
    loop {
        let ev = lector.read_event().map_err(|e| {
            format!(
                "XML mal formado (posición {}): {e}",
                lector.buffer_position()
            )
        })?;
        match ev {
            Event::Start(e) => {
                if let Some(p) = pila.last_mut() {
                    p.hijos += 1;
                }
                pila.push(abrir(&e)?);
            }
            Event::Empty(e) => {
                if let Some(p) = pila.last_mut() {
                    p.hijos += 1;
                }
                let n = abrir(&e)?;
                cerrar(n, &mut pila, &mut registros);
            }
            Event::End(_) => {
                if let Some(n) = pila.pop() {
                    cerrar(n, &mut pila, &mut registros);
                }
            }
            Event::Text(t) => {
                if let Some(p) = pila.last_mut() {
                    p.texto.push_str(&t.xml10_content());
                }
            }
            Event::CData(t) => {
                if let Some(p) = pila.last_mut() {
                    p.texto.push_str(&t);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(p) = pila.last_mut() {
                    if let Ok(Some(c)) = r.resolve_char_ref() {
                        p.texto.push(c);
                    } else {
                        let nombre: &str = &r;
                        match quick_xml::escape::resolve_predefined_entity(nombre) {
                            Some(s) => p.texto.push_str(s),
                            None => p.texto.push_str(&format!("&{nombre};")),
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(registros)
}

fn abrir(e: &BytesStart<'_>) -> Result<Nodo, String> {
    let nombre = e.local_name().as_ref().to_string();
    let mut hojas = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(|err| format!("atributo XML no válido: {err}"))?;
        let clave = a.key.local_name().as_ref().to_string();
        if a.key.as_ref().starts_with("xmlns") {
            continue;
        }
        let v = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|err| format!("atributo XML no válido: {err}"))?;
        hojas.push((format!("@{clave}"), v.trim().to_string()));
    }
    Ok(Nodo {
        nombre,
        hojas,
        hijos: 0,
        texto: String::new(),
    })
}

fn cerrar(n: Nodo, pila: &mut [Nodo], registros: &mut Vec<Registro>) {
    if n.hijos == 0 {
        // Hoja: su texto (y sus atributos) pasan al padre.
        if let Some(p) = pila.last_mut() {
            p.hojas.push((n.nombre.clone(), n.texto.trim().to_string()));
            for (k, v) in &n.hojas {
                p.hojas.push((format!("{}/{k}", n.nombre), v.clone()));
            }
        }
        // Un elemento vacío con varios atributos puede ser un movimiento: <Mov fecha=".." …/>
        if n.hojas.len() >= 2 {
            registros.push(Registro {
                nombre: n.nombre,
                hojas: n.hojas,
            });
        }
    } else {
        if let Some(p) = pila.last_mut() {
            for (k, v) in &n.hojas {
                p.hojas.push((format!("{}/{k}", n.nombre), v.clone()));
            }
        }
        registros.push(Registro {
            nombre: n.nombre,
            hojas: n.hojas,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_sencillo_con_entidades() {
        let x = r#"<?xml version="1.0"?>
<Extracto><Cuenta>ES00</Cuenta><Movimientos>
  <Movimiento><Fecha>03/11/2026</Fecha><Concepto>PEREZ &amp; HIJOS</Concepto>
    <Importe>-12,50</Importe><Saldo>100,00</Saldo></Movimiento>
  <Movimiento><Fecha>04/11/2026</Fecha><Concepto><![CDATA[BIZUM <ANA>]]></Concepto>
    <Importe>5,00</Importe><Saldo>105,00</Saldo></Movimiento>
</Movimientos></Extracto>"#;
        let p = analizar(x, &ConfigPerfil::default()).unwrap();
        assert_eq!(p.movimientos.len(), 2);
        assert_eq!(p.movimientos[0].concepto, "PEREZ & HIJOS");
        assert_eq!(p.movimientos[0].importe_cent, -1250);
        assert_eq!(p.movimientos[1].concepto, "BIZUM <ANA>");
        assert_eq!(p.movimientos[1].saldo_cent, Some(10500));
    }

    #[test]
    fn atributos() {
        let x = r#"<movs><mov fecha="2026-11-03" concepto="TASA DGT" importe="-28.87"/>
                   <mov fecha="2026-11-04" concepto="BIZUM" importe="10"/></movs>"#;
        let p = analizar(x, &ConfigPerfil::default()).unwrap();
        assert_eq!(p.movimientos.len(), 2);
        assert_eq!(p.movimientos[0].importe_cent, -2887);
    }

    #[test]
    fn mal_formado() {
        assert!(analizar("<a><b></a>", &ConfigPerfil::default()).is_err());
        assert!(analizar("<a><b>1</b></a>", &ConfigPerfil::default()).is_err());
    }

    #[test]
    fn perfil_explicito() {
        let x = "<r><x><d>03/11/2026</d><t>COSA</t><v>1,00</v></x><x><d>04/11/2026</d><t>OTRA</t><v>2,00</v></x></r>";
        let mut cfg = ConfigPerfil::default();
        assert!(analizar(x, &cfg).is_err());
        cfg.xml = ConfigXml {
            registro: Some("x".into()),
            fecha: Some("d".into()),
            concepto: Some("t".into()),
            importe: Some("v".into()),
            ..Default::default()
        };
        let p = analizar(x, &cfg).unwrap();
        assert_eq!(p.movimientos.len(), 2);
        assert_eq!(p.movimientos[1].importe_cent, 200);
    }
}
