//! Hoja de cálculo → tabla HTML.
//!
//! Se usa la primera hoja con contenido. Se conservan las celdas combinadas (`.xlsx` y `.xls`) y,
//! en `.xlsx`, el formato de cada celda: negrita, cursiva, subrayado, tamaño y color de letra,
//! relleno, bordes y alineación. Las filas vacías intermedias se mantienen como separación.

use super::{Bloques, abrir_zip};
use crate::facturas::motor::escapar;
use calamine::{
    BorderStyle, Data, Dimensions, HorizontalAlignment, Reader, Sheets, Style, StyleRange,
    UnderlineStyle,
};
use std::fmt::Write;
use std::io::Cursor;

/// Máximo de celdas que se convierten (una factura cabe holgadamente).
const MAX_FILAS: u32 = 500;
const MAX_COLUMNAS: u32 = 60;

pub const CSS: &str = "  table.hoja-calculo { width: 100%; }
  table.hoja-calculo td { padding: 2pt 4pt; vertical-align: top; }
  table.hoja-calculo td.n { text-align: right; white-space: nowrap; }
  table.hoja-calculo td.importe { white-space: nowrap; }
  table.hoja-calculo tr.vacia td { height: 10pt; }
";

/// Devuelve el cuerpo HTML y los avisos.
pub fn convertir(bytes: &[u8]) -> Result<(String, Vec<String>), String> {
    let mut libro = calamine::open_workbook_auto_from_rs(Cursor::new(bytes))
        .map_err(|e| format!("No se ha podido abrir la hoja de cálculo ({e})."))?;
    let mut avisos = Vec::new();

    let nombres = libro.sheet_names();
    let mut elegida = None;
    for nombre in &nombres {
        let rango = libro
            .worksheet_range(nombre)
            .map_err(|e| format!("No se ha podido leer la hoja «{nombre}» ({e})."))?;
        if rango
            .used_cells()
            .any(|(_, _, d)| !texto_celda(d).is_empty())
        {
            elegida = Some((nombre.clone(), rango));
            break;
        }
    }
    let Some((nombre, rango)) = elegida else {
        return Err("La hoja de cálculo está vacía.".into());
    };
    if nombres.len() > 1 {
        avisos.push(format!(
            "El libro tiene {} hojas; se ha usado «{nombre}».",
            nombres.len()
        ));
    }

    let estilos = libro
        .worksheet_style(&nombre)
        .unwrap_or_else(|_| StyleRange::empty());
    let combinadas: Vec<Dimensions> = match &mut libro {
        Sheets::Xlsx(x) => x.merge_cells_by_sheet_name(&nombre).unwrap_or_default(),
        Sheets::Xls(x) => x.merge_cells_by_sheet_name(&nombre).unwrap_or_default(),
        _ => Vec::new(),
    };
    if tiene_imagenes(bytes) {
        avisos.push(
            "Las imágenes de la hoja de cálculo (logotipos…) no se copian. Puedes añadirlas en \
             el editor o usar un documento .odt."
                .into(),
        );
    }

    // Zona con contenido: desde el inicio del rango hasta la última fila y columna con texto
    // (o con una celda combinada).
    let Some((f0, c0)) = rango.start() else {
        return Err("La hoja de cálculo está vacía.".into());
    };
    let (mut f1, mut c1) = (f0, c0);
    for (f, c, d) in rango.used_cells() {
        if !texto_celda(d).is_empty() {
            f1 = f1.max(f0 + f as u32);
            c1 = c1.max(c0 + c as u32);
        }
    }
    for d in &combinadas {
        if d.start.0 <= f1 && d.start.1 <= c1 {
            f1 = f1.max(d.end.0);
            c1 = c1.max(d.end.1);
        }
    }
    if f1 - f0 >= MAX_FILAS || c1 - c0 >= MAX_COLUMNAS {
        avisos.push(format!(
            "La hoja es muy grande; solo se han convertido las primeras {MAX_FILAS} filas y \
             {MAX_COLUMNAS} columnas."
        ));
        f1 = f1.min(f0 + MAX_FILAS - 1);
        c1 = c1.min(c0 + MAX_COLUMNAS - 1);
    }

    let con_bloques = !rango
        .used_cells()
        .any(|(_, _, d)| texto_celda(d).contains("{{#"));
    let mut bloques = Bloques::new(con_bloques);
    let mut out = String::from("<table class=\"hoja-calculo\">\n");
    for f in f0..=f1 {
        let celdas: Vec<String> = (c0..=c1)
            .map(|c| rango.get_value((f, c)).map(texto_celda).unwrap_or_default())
            .collect();
        let texto_fila = celdas.concat();
        bloques.antes(&texto_fila, &mut out);
        let mut fila = String::new();
        for (i, c) in (c0..=c1).enumerate() {
            let combinada = combinadas
                .iter()
                .find(|d| f >= d.start.0 && f <= d.end.0 && c >= d.start.1 && c <= d.end.1);
            let mut atributos = String::new();
            if let Some(d) = combinada {
                if (f, c) != d.start {
                    continue; // Cubierta por otra celda.
                }
                let filas = d.end.0.min(f1) - f + 1;
                let columnas = d.end.1.min(c1) - c + 1;
                if columnas > 1 {
                    let _ = write!(atributos, " colspan=\"{columnas}\"");
                }
                if filas > 1 {
                    let _ = write!(atributos, " rowspan=\"{filas}\"");
                }
            }
            let valor = rango.get_value((f, c));
            if matches!(valor, Some(Data::Float(_) | Data::Int(_))) {
                atributos.push_str(" class=\"n\"");
            } else if es_importe(&celdas[i]) {
                atributos.push_str(" class=\"importe\"");
            }
            let css = estilos.get((f, c)).map(css_celda).unwrap_or_default();
            if !css.is_empty() {
                let _ = write!(atributos, " style=\"{css}\"");
            }
            let _ = write!(fila, "<td{atributos}>{}</td>", escapar(&celdas[i]));
        }
        let clase = if texto_fila.trim().is_empty() && !fila.contains("style=") {
            " class=\"vacia\""
        } else {
            ""
        };
        let _ = writeln!(out, "  <tr{clase}>{fila}</tr>");
    }
    bloques.cerrar(&mut out);
    out.push_str("</table>\n");
    Ok((out, avisos))
}

/// ¿La celda es solo un marcador de importe? (Así «1.234,56 €» no se parte en dos líneas.)
fn es_importe(texto: &str) -> bool {
    const IMPORTES: &[&str] = &[
        "{{linea.precio}}",
        "{{linea.importe}}",
        "{{iva.base}}",
        "{{iva.cuota}}",
        "{{base}}",
        "{{iva}}",
        "{{irpf}}",
        "{{total}}",
    ];
    let t: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
    IMPORTES.contains(&t.as_str())
}

/// Texto que se ve en la celda.
fn texto_celda(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(n) => n.to_string(),
        // Es solo texto que aparece en la plantilla (no un importe que se calcule).
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
        Data::Float(f) => format!("{f:.2}").replace('.', ","),
        Data::Bool(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
        Data::DateTime(dt) => match dt.as_datetime() {
            Some(x) => x.format("%d/%m/%Y").to_string(),
            None => dt.to_string(),
        },
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
    }
}

fn css_celda(s: &Style) -> String {
    let mut css = String::new();
    if let Some(f) = &s.font {
        if f.is_bold() {
            css.push_str("font-weight:bold;");
        }
        if f.is_italic() {
            css.push_str("font-style:italic;");
        }
        if f.underline != UnderlineStyle::None {
            css.push_str("text-decoration:underline;");
        }
        if let Some(t) = f.size
            && t > 0.0
            && (t - 11.0).abs() > 0.01
        {
            let _ = write!(css, "font-size:{t}pt;");
        }
        if let Some(c) = f.color
            && !c.is_black()
        {
            let _ = write!(css, "color:{c};");
        }
    }
    if let Some(r) = &s.fill
        && r.is_visible()
        && let Some(c) = r.get_color()
        && !c.is_white()
    {
        let _ = write!(css, "background:{c};");
    }
    if let Some(b) = &s.borders {
        for (lado, borde) in [
            ("top", &b.top),
            ("right", &b.right),
            ("bottom", &b.bottom),
            ("left", &b.left),
        ] {
            let estilo = match borde.style {
                BorderStyle::None => continue,
                BorderStyle::Medium | BorderStyle::MediumDashed => "2px solid",
                BorderStyle::Thick => "3px solid",
                BorderStyle::Double => "3px double",
                BorderStyle::Dashed | BorderStyle::DashDot | BorderStyle::DashDotDot => {
                    "1px dashed"
                }
                BorderStyle::Dotted | BorderStyle::Hair => "1px dotted",
                _ => "1px solid",
            };
            let color = borde
                .color
                .map(|c| c.to_string())
                .unwrap_or_else(|| "#000".into());
            let _ = write!(css, "border-{lado}:{estilo} {color};");
        }
    }
    if let Some(a) = &s.alignment {
        let alin = match a.horizontal {
            HorizontalAlignment::Left => Some("left"),
            HorizontalAlignment::Center | HorizontalAlignment::CenterContinuous => Some("center"),
            HorizontalAlignment::Right => Some("right"),
            HorizontalAlignment::Justify => Some("justify"),
            _ => None,
        };
        if let Some(x) = alin {
            let _ = write!(css, "text-align:{x};");
        }
        if a.wrap_text {
            css.push_str("white-space:normal;");
        }
    }
    css
}

/// ¿El `.xlsx` lleva imágenes? (Solo se mira; no se copian.)
fn tiene_imagenes(bytes: &[u8]) -> bool {
    abrir_zip(bytes)
        .map(|z| {
            z.file_names()
                .any(|n| n.is_ok_and(|n| n.starts_with("xl/media/")))
        })
        .unwrap_or(false)
}
