//! Genera plantillas HTML de factura a partir de documentos hechos con otros programas:
//! hojas de cálculo (`.xlsx`, `.xls`, `.ods`) y documentos de texto OpenDocument (`.odt`).
//!
//! La idea es que el usuario siga diseñando su factura donde está acostumbrado (Excel,
//! LibreOffice) y escriba los marcadores (`{{cliente_nombre}}`, `{{linea.concepto}}`…) en las
//! celdas o en el texto. Aquí se convierte a HTML conservando el formato básico (negrita,
//! tamaños, colores, alineación, bordes, celdas combinadas, imágenes del `.odt`) y:
//!
//! - Se arreglan los marcadores que el procesador de textos haya partido con etiquetas
//!   (`{{cli<span>ente</span>}}`), ver [`reparar_marcadores`].
//! - Las filas (o párrafos) que contienen `{{linea.…}}` se meten en un bloque
//!   `{{#lineas}} … {{/lineas}}` para que se repitan por cada línea; las que contienen `{{iva.…}}`,
//!   en `{{#desglose_iva}} … {{/desglose_iva}}`. Si el documento ya trae algún bloque
//!   (`{{#…}}`), no se añade ninguno: se respeta lo que haya hecho el usuario.
//!
//! El resultado no se guarda: se devuelve para que el usuario lo revise en el editor.

mod excel;
mod odt;

use crate::facturas::motor::escapar;
use crate::facturas::plantillas;
use crate::web::error::validacion;
use anyhow::Result;
use serde::Serialize;
use std::io::{Cursor, Read};

/// Cabecera de los ficheros OLE2 (Excel 97-2003, `.xls`).
const FIRMA_OLE2: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// Cabecera ZIP (`.xlsx`, `.ods`, `.odt`).
const FIRMA_ZIP: &[u8] = b"PK\x03\x04";
/// Tamaño máximo de un fichero descomprimido dentro del ZIP (protege de «bombas zip»).
const MAX_DESCOMPRIMIDO: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origen {
    Excel,
    Odt,
    Html,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resultado {
    /// Nombre propuesto para la plantilla (el del fichero sin extensión).
    pub nombre: String,
    pub origen: Origen,
    pub html: String,
    /// Cosas que conviene revisar (marcadores desconocidos, hojas ignoradas…).
    pub avisos: Vec<String>,
    /// Marcadores encontrados.
    pub marcadores: Vec<String>,
}

/// Convierte el fichero subido. Se mira el contenido, no la extensión.
pub fn convertir(nombre_fichero: &str, bytes: &[u8]) -> Result<Resultado> {
    let nombre = nombre_propuesto(nombre_fichero);
    let (origen, html, mut avisos) = if bytes.starts_with(FIRMA_OLE2) {
        let (cuerpo, avisos) = excel::convertir(bytes).map_err(validacion)?;
        (
            Origen::Excel,
            documento(&nombre, excel::CSS, &cuerpo),
            avisos,
        )
    } else if bytes.starts_with(FIRMA_ZIP) {
        match tipo_zip(bytes)? {
            TipoZip::Odt => {
                let (cuerpo, css, avisos) = odt::convertir(bytes).map_err(validacion)?;
                (Origen::Odt, documento(&nombre, &css, &cuerpo), avisos)
            }
            TipoZip::HojaDeCalculo => {
                let (cuerpo, avisos) = excel::convertir(bytes).map_err(validacion)?;
                (
                    Origen::Excel,
                    documento(&nombre, excel::CSS, &cuerpo),
                    avisos,
                )
            }
        }
    } else if parece_html(bytes) {
        let texto = String::from_utf8_lossy(bytes).into_owned();
        (Origen::Html, texto, Vec::new())
    } else {
        return Err(validacion(
            "Este fichero no se puede convertir. Usa una hoja de cálculo (.xlsx, .xls, .ods), \
             un documento de LibreOffice Writer (.odt) o una página HTML.",
        ));
    };
    let html = reparar_marcadores(&html);

    let mut marcadores = Vec::new();
    match plantillas::revisar(&html) {
        Ok((p, mas)) => {
            marcadores = p.marcadores().into_iter().collect();
            avisos.extend(mas);
        }
        Err(e) => avisos.insert(0, format!("Hay que corregir la plantilla: {e}")),
    }
    if marcadores.is_empty() {
        avisos.insert(
            0,
            "No se ha encontrado ningún marcador. Escribe en el documento los datos que cambian \
             en cada factura como {{cliente_nombre}}, {{numero}} o {{total}}, o añádelos ahora \
             en el editor."
                .into(),
        );
    }
    Ok(Resultado {
        nombre,
        origen,
        html,
        avisos,
        marcadores,
    })
}

fn nombre_propuesto(fichero: &str) -> String {
    let base = fichero.rsplit(['/', '\\']).next().unwrap_or(fichero);
    let sin_ext = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let limpio: String = sin_ext.trim().chars().take(80).collect();
    if limpio.is_empty() {
        "Plantilla importada".into()
    } else {
        limpio
    }
}

fn parece_html(bytes: &[u8]) -> bool {
    let inicio = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    let inicio = inicio.trim_start_matches('\u{feff}').trim_start();
    inicio.starts_with("<!doctype html") || inicio.starts_with("<html") || inicio.contains("<body")
}

enum TipoZip {
    Odt,
    HojaDeCalculo,
}

fn tipo_zip(bytes: &[u8]) -> Result<TipoZip> {
    let mut zip = abrir_zip(bytes).map_err(validacion)?;
    if let Ok(mimetype) = leer_zip(&mut zip, "mimetype") {
        let m = String::from_utf8_lossy(&mimetype);
        if m.starts_with("application/vnd.oasis.opendocument.text") {
            return Ok(TipoZip::Odt);
        }
        if m.starts_with("application/vnd.oasis.opendocument.spreadsheet") {
            return Ok(TipoZip::HojaDeCalculo);
        }
        return Err(validacion(format!(
            "Este documento de OpenDocument no se puede convertir ({m}). Usa un .odt o un .ods."
        )));
    }
    if zip.by_name("xl/workbook.xml").is_ok() || zip.by_name("xl/workbook.bin").is_ok() {
        return Ok(TipoZip::HojaDeCalculo);
    }
    if zip.by_name("word/document.xml").is_ok() {
        return Err(validacion(
            "Los documentos de Word (.docx) no se pueden convertir directamente. Ábrelo con \
             LibreOffice y guárdalo como .odt, o guárdalo desde Word como «Página web» (.html).",
        ));
    }
    Err(validacion(
        "Este fichero comprimido no es una hoja de cálculo ni un documento .odt.",
    ))
}

type Zip<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

fn abrir_zip(bytes: &[u8]) -> Result<Zip<'_>, String> {
    zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("No se ha podido abrir el documento ({e})."))
}

fn leer_zip(zip: &mut Zip<'_>, ruta: &str) -> Result<Vec<u8>, String> {
    let entrada = zip
        .by_name(ruta)
        .map_err(|_| format!("Al documento le falta «{ruta}»."))?;
    let mut datos = Vec::new();
    entrada
        .take(MAX_DESCOMPRIMIDO + 1)
        .read_to_end(&mut datos)
        .map_err(|e| format!("No se ha podido leer «{ruta}» ({e})."))?;
    if datos.len() as u64 > MAX_DESCOMPRIMIDO {
        return Err(format!("«{ruta}» es demasiado grande."));
    }
    Ok(datos)
}

/// Página completa con el CSS común más el propio de cada formato.
fn documento(titulo: &str, css: &str, cuerpo: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n\
         <title>{} {{{{numero}}}}</title>\n<style>\n{CSS_BASE}{css}</style>\n</head>\n<body>\n\
         <div class=\"hoja\">\n{cuerpo}</div>\n</body>\n</html>\n",
        escapar(titulo)
    )
}

const CSS_BASE: &str = "  @page { size: A4; margin: 15mm; }
  body { font-family: Arial, Helvetica, sans-serif; font-size: 10pt; color: #000; margin: 0; }
  .hoja { max-width: 190mm; margin: 0 auto; }
  table { border-collapse: collapse; }
  img { max-width: 100%; }
";

/// Qué bloque necesita un trozo de texto según los marcadores que contiene.
fn bloque_para(texto: &str) -> Option<&'static str> {
    if texto.contains("{{linea.") {
        Some("lineas")
    } else if texto.contains("{{iva.") {
        Some("desglose_iva")
    } else {
        None
    }
}

/// Va escribiendo elementos hermanos y abre o cierra bloques `{{#…}}` según haga falta, de modo
/// que varias filas seguidas con `{{linea.…}}` queden en el mismo bloque.
struct Bloques {
    activo: bool,
    abierto: Option<&'static str>,
}

impl Bloques {
    fn new(activo: bool) -> Self {
        Self {
            activo,
            abierto: None,
        }
    }

    /// Antes de escribir un elemento cuyo texto es `texto`.
    fn antes(&mut self, texto: &str, out: &mut String) {
        if !self.activo {
            return;
        }
        let quiere = bloque_para(texto);
        if quiere != self.abierto {
            self.cerrar(out);
            if let Some(b) = quiere {
                out.push_str(&format!("{{{{#{b}}}}}\n"));
                self.abierto = Some(b);
            }
        }
    }

    fn cerrar(&mut self, out: &mut String) {
        if let Some(b) = self.abierto.take() {
            out.push_str(&format!("{{{{/{b}}}}}\n"));
        }
    }
}

/// Quita las etiquetas HTML que hayan quedado dentro de un marcador y los espacios duros.
///
/// Los procesadores de texto suelen partir lo que se escribe en trozos con formato distinto
/// (corrector ortográfico, cambios de fuente…), así que `{{cliente_nombre}}` puede acabar como
/// `{{cliente_<span>nombre</span>}}`. Se conservan las etiquetas fuera de las llaves.
pub fn reparar_marcadores(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut resto = html;
    while let Some(i) = resto.find("{{") {
        out.push_str(&resto[..i]);
        let tras = &resto[i + 2..];
        let Some(fin) = tras.find("}}") else {
            out.push_str(&resto[i..]);
            return out;
        };
        let dentro = &tras[..fin];
        // Si dentro hay otro «{{», no es un marcador partido sino llaves sueltas.
        if dentro.contains("{{") || dentro.len() > 400 {
            out.push_str("{{");
            resto = tras;
            continue;
        }
        let mut limpio = String::new();
        let mut en_etiqueta = false;
        for c in dentro.chars() {
            match c {
                '<' => en_etiqueta = true,
                '>' => en_etiqueta = false,
                _ if !en_etiqueta => limpio.push(c),
                _ => {}
            }
        }
        let limpio = limpio
            .replace("&nbsp;", "")
            .replace('\u{a0}', "")
            .replace("&#160;", "");
        out.push_str("{{");
        out.push_str(limpio.trim());
        out.push_str("}}");
        resto = &tras[fin + 2..];
    }
    out.push_str(resto);
    out
}

/// Codifica en base64 (para incrustar imágenes como `data:`).
fn base64(datos: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(datos.len().div_ceil(3) * 4);
    for trozo in datos.chunks(3) {
        let b = [
            trozo[0],
            *trozo.get(1).unwrap_or(&0),
            *trozo.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= trozo.len() {
                out.push(ALFABETO[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Tipo MIME de una imagen por su extensión.
fn mime_imagen(ruta: &str) -> Option<&'static str> {
    let ext = ruta.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marcadores_partidos() {
        assert_eq!(
            reparar_marcadores("<p>{{cli<span class=\"x\">ente_</span>nombre}}</p>"),
            "<p>{{cliente_nombre}}</p>"
        );
        assert_eq!(reparar_marcadores("{{ total&nbsp;}}"), "{{total}}");
        assert_eq!(reparar_marcadores("a {{ b {{c}} d"), "a {{ b {{c}} d");
        assert_eq!(reparar_marcadores("sin cierre {{x"), "sin cierre {{x");
    }

    #[test]
    fn codificacion_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn bloques_agrupan_filas_seguidas() {
        let mut b = Bloques::new(true);
        let mut out = String::new();
        for fila in [
            "cabecera",
            "{{linea.concepto}}",
            "{{linea.importe}}",
            "{{iva.tipo}}",
            "fin",
        ] {
            b.antes(fila, &mut out);
            out.push_str(fila);
            out.push('\n');
        }
        b.cerrar(&mut out);
        assert_eq!(
            out,
            "cabecera\n{{#lineas}}\n{{linea.concepto}}\n{{linea.importe}}\n{{/lineas}}\n\
             {{#desglose_iva}}\n{{iva.tipo}}\n{{/desglose_iva}}\nfin\n"
        );
    }

    #[test]
    fn nombres_y_formatos() {
        assert_eq!(
            nombre_propuesto("C:\\docs\\Factura 2026.xlsx"),
            "Factura 2026"
        );
        assert_eq!(nombre_propuesto(".odt"), ".odt");
        assert!(convertir("x.txt", b"hola").is_err());
        let r = convertir("p.html", b"<!doctype html><p>{{total}}</p>").unwrap();
        assert_eq!(r.origen, Origen::Html);
        assert_eq!(r.marcadores, vec!["total"]);
    }
}
