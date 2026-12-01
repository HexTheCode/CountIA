//! Documento de texto OpenDocument (`.odt`, LibreOffice Writer) → HTML.
//!
//! Se lee `content.xml` (y `styles.xml` para los estilos con nombre y la cabecera y el pie de
//! página) y se convierte a un árbol sencillo que luego se pinta como HTML. Se conservan
//! encabezados, párrafos, listas, tablas (con celdas combinadas y anchos de columna), imágenes
//! (incrustadas como `data:`), saltos de línea y el formato básico de los estilos: negrita,
//! cursiva, subrayado, tamaño, color, fondo, alineación, bordes y márgenes.
//!
//! Los elementos que no se conocen se recorren por dentro (se conserva su texto); los que no
//! deben verse (comentarios, cambios registrados, notas al pie…) se descartan.

use super::{Bloques, abrir_zip, base64, leer_zip, mime_imagen};
use crate::facturas::motor::escapar;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use std::fmt::Write;

/// Máximo de repeticiones de una fila o columna (`number-rows-repeated`).
const MAX_REPETICIONES: usize = 100;
/// Máximo de imágenes incrustadas (en bytes, sumadas).
const MAX_IMAGENES: usize = 4 * 1024 * 1024;

pub const CSS: &str = "  p { margin: 0 0 4pt; }
  td { padding: 2pt 4pt; vertical-align: top; }
";

#[derive(Debug, Clone)]
enum Nodo {
    Texto(String),
    Elemento(Elemento),
}

#[derive(Debug, Clone)]
struct Elemento {
    nombre: String,
    atributos: Vec<(String, String)>,
    hijos: Vec<Nodo>,
}

impl Elemento {
    fn attr(&self, nombre: &str) -> Option<&str> {
        self.atributos
            .iter()
            .find(|(k, _)| k == nombre)
            .map(|(_, v)| v.as_str())
    }

    fn hijos_elemento<'a>(&'a self, nombre: &'a str) -> impl Iterator<Item = &'a Elemento> {
        self.hijos.iter().filter_map(move |n| match n {
            Nodo::Elemento(e) if e.nombre == nombre => Some(e),
            _ => None,
        })
    }

    fn buscar(&self, nombre: &str) -> Option<&Elemento> {
        for h in &self.hijos {
            if let Nodo::Elemento(e) = h {
                if e.nombre == nombre {
                    return Some(e);
                }
                if let Some(x) = e.buscar(nombre) {
                    return Some(x);
                }
            }
        }
        None
    }
}

/// Lee un XML completo como árbol. Los nombres conservan el prefijo (`text:p`).
fn analizar_xml(datos: &[u8]) -> Result<Elemento, String> {
    let texto = String::from_utf8_lossy(datos);
    let mut lector = Reader::from_str(&texto);
    let mut pila = vec![Elemento {
        nombre: String::new(),
        atributos: Vec::new(),
        hijos: Vec::new(),
    }];
    let error = |e: quick_xml::Error, pos: u64| format!("El documento está dañado ({e}, {pos}).");
    loop {
        let ev = lector
            .read_event()
            .map_err(|e| error(e, lector.buffer_position()))?;
        match ev {
            Event::Start(e) => pila.push(abrir(&e)?),
            Event::Empty(e) => {
                let el = abrir(&e)?;
                if let Some(p) = pila.last_mut() {
                    p.hijos.push(Nodo::Elemento(el));
                }
            }
            Event::End(_) => {
                if pila.len() > 1
                    && let Some(el) = pila.pop()
                    && let Some(p) = pila.last_mut()
                {
                    p.hijos.push(Nodo::Elemento(el));
                }
            }
            Event::Text(t) => añadir_texto(&mut pila, &t.xml10_content()),
            Event::CData(t) => añadir_texto(&mut pila, t.as_ref()),
            Event::GeneralRef(r) => {
                let s = if let Ok(Some(c)) = r.resolve_char_ref() {
                    c.to_string()
                } else {
                    let nombre: &str = &r;
                    quick_xml::escape::resolve_predefined_entity(nombre)
                        .unwrap_or_default()
                        .to_string()
                };
                añadir_texto(&mut pila, &s);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    while pila.len() > 1 {
        let el = pila.pop().expect("pila no vacía");
        if let Some(p) = pila.last_mut() {
            p.hijos.push(Nodo::Elemento(el));
        }
    }
    Ok(pila.pop().expect("raíz"))
}

fn añadir_texto(pila: &mut [Elemento], s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(p) = pila.last_mut() {
        if let Some(Nodo::Texto(t)) = p.hijos.last_mut() {
            t.push_str(s);
        } else {
            p.hijos.push(Nodo::Texto(s.to_string()));
        }
    }
}

fn abrir(e: &BytesStart<'_>) -> Result<Elemento, String> {
    let nombre = e.name().as_ref().to_string();
    let mut atributos = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(|err| format!("El documento está dañado ({err})."))?;
        let clave = a.key.as_ref().to_string();
        if clave.starts_with("xmlns") {
            continue;
        }
        let v = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|err| format!("El documento está dañado ({err})."))?;
        atributos.push((clave, v.into_owned()));
    }
    Ok(Elemento {
        nombre,
        atributos,
        hijos: Vec::new(),
    })
}

// --- Estilos --------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Estilo {
    padre: Option<String>,
    /// Propiedades CSS, en orden; las del estilo hijo sustituyen a las del padre.
    css: Vec<(String, String)>,
    /// Nivel de lista numerada, para elegir `<ol>` o `<ul>`.
    numerada: bool,
}

/// Estilos por familia y nombre (`paragraph/P1`, `text/T3`, `table-cell/Tabla1.A1`…).
#[derive(Default)]
struct Estilos {
    mapa: HashMap<String, Estilo>,
}

impl Estilos {
    fn cargar(&mut self, raiz: &Elemento) {
        for seccion in ["office:styles", "office:automatic-styles"] {
            let Some(s) = raiz.buscar(seccion) else {
                continue;
            };
            for e in s.hijos_elemento("style:style") {
                let (Some(nombre), Some(familia)) = (e.attr("style:name"), e.attr("style:family"))
                else {
                    continue;
                };
                let mut estilo = Estilo {
                    padre: e.attr("style:parent-style-name").map(String::from),
                    ..Estilo::default()
                };
                for hijo in e.hijos.iter().filter_map(|n| match n {
                    Nodo::Elemento(x) => Some(x),
                    _ => None,
                }) {
                    propiedades(hijo, &mut estilo.css);
                }
                self.mapa.insert(format!("{familia}/{nombre}"), estilo);
            }
            for e in s.hijos_elemento("text:list-style") {
                if let Some(nombre) = e.attr("style:name") {
                    let numerada = e
                        .hijos_elemento("text:list-level-style-number")
                        .next()
                        .is_some();
                    self.mapa.insert(
                        format!("list/{nombre}"),
                        Estilo {
                            numerada,
                            ..Estilo::default()
                        },
                    );
                }
            }
        }
    }

    /// CSS en línea de un estilo, con los de sus padres.
    fn css(&self, familia: &str, nombre: Option<&str>) -> String {
        let mut cadena = Vec::new();
        let mut actual = nombre.map(String::from);
        while let Some(n) = actual {
            if cadena.len() > 20 {
                break; // Evita bucles en documentos mal formados.
            }
            let Some(e) = self.mapa.get(&format!("{familia}/{n}")) else {
                break;
            };
            cadena.push(e);
            actual = e.padre.clone();
        }
        let mut propiedades: Vec<(String, String)> = Vec::new();
        for e in cadena.iter().rev() {
            for (k, v) in &e.css {
                if let Some(p) = propiedades.iter_mut().find(|(pk, _)| pk == k) {
                    p.1 = v.clone();
                } else {
                    propiedades.push((k.clone(), v.clone()));
                }
            }
        }
        propiedades
            .iter()
            .map(|(k, v)| format!("{k}:{v};"))
            .collect()
    }

    fn numerada(&self, nombre: Option<&str>) -> bool {
        nombre
            .and_then(|n| self.mapa.get(&format!("list/{n}")))
            .is_some_and(|e| e.numerada)
    }
}

/// Valor CSS seguro: sin caracteres que permitan salirse del atributo `style`.
fn valor_css(v: &str) -> Option<String> {
    let v = v.trim();
    let ok = !v.is_empty()
        && v.len() < 80
        && v.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '#' | '.' | ' ' | '%' | '-' | ',' | '(' | ')')
        });
    ok.then(|| v.to_string())
}

/// Traduce las propiedades de un `style:*-properties` a CSS.
fn propiedades(e: &Elemento, css: &mut Vec<(String, String)>) {
    let mut poner = |k: &str, v: &str| {
        if let Some(v) = valor_css(v) {
            css.push((k.to_string(), v));
        }
    };
    for (k, v) in &e.atributos {
        match k.as_str() {
            "fo:font-weight" if v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600) => {
                poner("font-weight", "bold")
            }
            "fo:font-weight" if v == "normal" => poner("font-weight", "normal"),
            "fo:font-style" => poner("font-style", v),
            "style:text-underline-style" if v != "none" => poner("text-decoration", "underline"),
            "style:text-line-through-style" if v != "none" => {
                poner("text-decoration", "line-through")
            }
            "fo:font-size" if !v.ends_with('%') => poner("font-size", v),
            "fo:color" => poner("color", v),
            "fo:background-color" if v != "transparent" => poner("background", v),
            "fo:text-align" => {
                let a = match v.as_str() {
                    "start" | "left" => "left",
                    "end" | "right" => "right",
                    "center" => "center",
                    "justify" => "justify",
                    _ => continue,
                };
                poner("text-align", a)
            }
            "fo:margin-top" | "fo:margin-bottom" | "fo:margin-left" | "fo:margin-right"
                if e.nombre == "style:paragraph-properties" =>
            {
                poner(&k[3..], v)
            }
            "fo:border" | "fo:border-top" | "fo:border-bottom" | "fo:border-left"
            | "fo:border-right"
                if v != "none" =>
            {
                poner(&k[3..], v)
            }
            "fo:padding" if e.nombre == "style:table-cell-properties" => poner("padding", v),
            "style:vertical-align" if e.nombre == "style:table-cell-properties" => {
                poner("vertical-align", v)
            }
            "style:column-width" => poner("width", v),
            "style:width" if e.nombre == "style:table-properties" => poner("width", v),
            "style:font-name" | "fo:font-family" => {
                let f = v.trim_matches('\'');
                if f.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') {
                    poner("font-family", &format!("{f}, sans-serif"))
                }
            }
            _ => {}
        }
    }
}

// --- Conversión -----------------------------------------------------------------------------

struct Pintor<'a> {
    estilos: Estilos,
    zip: super::Zip<'a>,
    imagenes_bytes: usize,
    avisos: Vec<String>,
    con_bloques: bool,
    /// Se está pintando algo que ya va dentro de un bloque `{{#…}}` (no se abren otros).
    en_bloque: bool,
}

/// Devuelve el cuerpo HTML, el CSS y los avisos.
pub fn convertir(bytes: &[u8]) -> Result<(String, String, Vec<String>), String> {
    let mut zip = abrir_zip(bytes)?;
    let contenido = analizar_xml(&leer_zip(&mut zip, "content.xml")?)?;
    let estilos_xml = leer_zip(&mut zip, "styles.xml")
        .ok()
        .and_then(|d| analizar_xml(&d).ok());

    let mut estilos = Estilos::default();
    if let Some(s) = &estilos_xml {
        estilos.cargar(s);
    }
    estilos.cargar(&contenido);

    let cuerpo = contenido
        .buscar("office:text")
        .ok_or("El documento no tiene texto (¿es un .odt de LibreOffice Writer?).")?;
    let con_bloques = !texto_plano_elemento(cuerpo).contains("{{#");
    let mut p = Pintor {
        estilos,
        zip,
        imagenes_bytes: 0,
        avisos: Vec::new(),
        con_bloques,
        en_bloque: false,
    };

    let mut out = String::new();
    // Cabecera y pie de la primera página maestra (logotipos, datos de la empresa…).
    let pagina = estilos_xml
        .as_ref()
        .and_then(|s| s.buscar("office:master-styles"))
        .and_then(|m| m.hijos_elemento("style:master-page").next())
        .cloned();
    if let Some(cab) = pagina.as_ref().and_then(|m| m.buscar("style:header")) {
        out.push_str("<header>\n");
        p.hijos(&cab.hijos, &mut out);
        out.push_str("</header>\n");
    }
    p.hijos(&cuerpo.hijos, &mut out);
    if let Some(pie) = pagina.as_ref().and_then(|m| m.buscar("style:footer")) {
        out.push_str("<footer>\n");
        p.hijos(&pie.hijos, &mut out);
        out.push_str("</footer>\n");
    }
    Ok((out, CSS.to_string(), p.avisos))
}

fn texto_plano(n: &Nodo) -> String {
    match n {
        Nodo::Texto(t) => t.clone(),
        Nodo::Elemento(e) => texto_plano_elemento(e),
    }
}

fn texto_plano_elemento(e: &Elemento) -> String {
    if OCULTOS.contains(&e.nombre.as_str()) {
        return String::new();
    }
    e.hijos.iter().map(texto_plano).collect()
}

/// Elementos que no se muestran.
const OCULTOS: &[&str] = &[
    "office:annotation",
    "office:annotation-end",
    "office:forms",
    "text:tracked-changes",
    "text:sequence-decls",
    "text:variable-decls",
    "text:user-field-decls",
    "text:note",
    "text:bookmark",
    "text:bookmark-start",
    "text:bookmark-end",
    "text:soft-page-break",
    "table:table-column",
    "table:covered-table-cell",
    "draw:a11y-description",
    "svg:title",
    "svg:desc",
];

/// ¿Este elemento cuenta como una «fila» que puede ir en un bloque `{{#lineas}}`?
fn es_fila(nombre: &str) -> bool {
    matches!(
        nombre,
        "table:table-row" | "text:p" | "text:h" | "text:list-item"
    )
}

fn atributo_estilo(css: &str) -> String {
    if css.is_empty() {
        String::new()
    } else {
        format!(" style=\"{}\"", escapar(css))
    }
}

impl Pintor<'_> {
    fn hijos(&mut self, hijos: &[Nodo], out: &mut String) {
        let mut bloques = Bloques::new(self.con_bloques && !self.en_bloque);
        for n in hijos {
            if let Nodo::Elemento(e) = n
                && es_fila(&e.nombre)
            {
                bloques.antes(&texto_plano_elemento(e), out);
            }
            let antes = self.en_bloque;
            self.en_bloque |= bloques.abierto.is_some();
            self.nodo(n, out);
            self.en_bloque = antes;
        }
        bloques.cerrar(out);
    }

    fn nodo(&mut self, n: &Nodo, out: &mut String) {
        match n {
            Nodo::Texto(t) => out.push_str(&escapar(t)),
            Nodo::Elemento(e) => self.elemento(e, out),
        }
    }

    fn elemento(&mut self, e: &Elemento, out: &mut String) {
        let nombre = e.nombre.as_str();
        if OCULTOS.contains(&nombre) {
            return;
        }
        match nombre {
            "text:p" => {
                let css = self.estilos.css("paragraph", e.attr("text:style-name"));
                let _ = write!(out, "<p{}>", atributo_estilo(&css));
                if texto_plano_elemento(e).trim().is_empty() && !contiene_imagen(e) {
                    out.push_str("&nbsp;");
                }
                self.hijos(&e.hijos, out);
                out.push_str("</p>\n");
            }
            "text:h" => {
                let nivel = e
                    .attr("text:outline-level")
                    .and_then(|n| n.parse::<u8>().ok())
                    .unwrap_or(1)
                    .clamp(1, 6);
                let css = self.estilos.css("paragraph", e.attr("text:style-name"));
                let _ = write!(out, "<h{nivel}{}>", atributo_estilo(&css));
                self.hijos(&e.hijos, out);
                let _ = writeln!(out, "</h{nivel}>");
            }
            "text:span" => {
                let css = self.estilos.css("text", e.attr("text:style-name"));
                if css.is_empty() {
                    self.hijos(&e.hijos, out);
                } else {
                    let _ = write!(out, "<span{}>", atributo_estilo(&css));
                    self.hijos(&e.hijos, out);
                    out.push_str("</span>");
                }
            }
            "text:a" => {
                let href = e.attr("xlink:href").unwrap_or("");
                let seguro = ["http://", "https://", "mailto:"]
                    .iter()
                    .any(|p| href.starts_with(p));
                if seguro {
                    let _ = write!(out, "<a href=\"{}\">", escapar(href));
                    self.hijos(&e.hijos, out);
                    out.push_str("</a>");
                } else {
                    self.hijos(&e.hijos, out);
                }
            }
            "text:line-break" => out.push_str("<br>"),
            "text:tab" => out.push_str("&emsp;"),
            "text:s" => {
                let n = e
                    .attr("text:c")
                    .and_then(|c| c.parse::<usize>().ok())
                    .unwrap_or(1)
                    .min(50);
                out.push_str(&"&nbsp;".repeat(n));
            }
            "text:list" => {
                let etiqueta = if self.estilos.numerada(e.attr("text:style-name")) {
                    "ol"
                } else {
                    "ul"
                };
                let _ = writeln!(out, "<{etiqueta}>");
                self.hijos(&e.hijos, out);
                let _ = writeln!(out, "</{etiqueta}>");
            }
            "text:list-item" | "text:list-header" => {
                out.push_str("<li>");
                self.hijos(&e.hijos, out);
                out.push_str("</li>\n");
            }
            "table:table" => self.tabla(e, out),
            "table:table-row" => {
                let repetir = repeticiones(e.attr("table:number-rows-repeated"));
                let css = self.estilos.css("table-row", e.attr("table:style-name"));
                for _ in 0..repetir {
                    let _ = write!(out, "<tr{}>", atributo_estilo(&css));
                    self.hijos(&e.hijos, out);
                    out.push_str("</tr>\n");
                }
            }
            "table:table-cell" => {
                let mut atributos = String::new();
                for (attr, html) in [
                    ("table:number-columns-spanned", "colspan"),
                    ("table:number-rows-spanned", "rowspan"),
                ] {
                    if let Some(n) = e.attr(attr).and_then(|n| n.parse::<usize>().ok())
                        && n > 1
                    {
                        let _ = write!(atributos, " {html}=\"{}\"", n.min(MAX_REPETICIONES));
                    }
                }
                let css = self.estilos.css("table-cell", e.attr("table:style-name"));
                atributos.push_str(&atributo_estilo(&css));
                let repetir = repeticiones(e.attr("table:number-columns-repeated"));
                for _ in 0..repetir {
                    let _ = write!(out, "<td{atributos}>");
                    self.hijos(&e.hijos, out);
                    out.push_str("</td>");
                }
            }
            "draw:frame" => self.marco(e, out),
            _ => self.hijos(&e.hijos, out),
        }
    }

    fn tabla(&mut self, e: &Elemento, out: &mut String) {
        let css = self.estilos.css("table", e.attr("table:style-name"));
        let _ = writeln!(out, "<table{}>", atributo_estilo(&css));
        let columnas: Vec<&Elemento> = columnas(e);
        if !columnas.is_empty() {
            out.push_str("<colgroup>");
            for c in columnas {
                let css = self.estilos.css("table-column", c.attr("table:style-name"));
                for _ in 0..repeticiones(c.attr("table:number-columns-repeated")) {
                    let _ = write!(out, "<col{}>", atributo_estilo(&css));
                }
            }
            out.push_str("</colgroup>\n");
        }
        // Las filas pueden estar en table:table-header-rows, table:table-rows…; se aplanan para
        // que los bloques {{#lineas}} agrupen filas seguidas aunque estén en grupos distintos.
        let mut filas: Vec<Nodo> = Vec::new();
        aplanar_filas(e, &mut filas);
        self.hijos(&filas, out);
        out.push_str("</table>\n");
    }

    fn marco(&mut self, e: &Elemento, out: &mut String) {
        let Some(img) = e.buscar("draw:image") else {
            // Cuadro de texto u otro objeto: se muestra su contenido.
            self.hijos(&e.hijos, out);
            return;
        };
        let Some(ruta) = img.attr("xlink:href") else {
            return;
        };
        let Some(mime) = mime_imagen(ruta) else {
            self.avisos.push(format!(
                "La imagen «{ruta}» tiene un formato que no se puede mostrar; se ha quitado."
            ));
            return;
        };
        let datos = match leer_zip(&mut self.zip, ruta) {
            Ok(d) => d,
            Err(_) => {
                self.avisos.push(
                    "Hay una imagen enlazada (no incluida en el documento) que se ha quitado."
                        .into(),
                );
                return;
            }
        };
        if self.imagenes_bytes + datos.len() > MAX_IMAGENES {
            self.avisos.push(
                "Las imágenes del documento ocupan demasiado; se han quitado algunas.".into(),
            );
            return;
        }
        self.imagenes_bytes += datos.len();
        let mut css = String::new();
        for (attr, prop) in [("svg:width", "width"), ("svg:height", "height")] {
            if let Some(v) = e.attr(attr).and_then(valor_css) {
                let _ = write!(css, "{prop}:{v};");
            }
        }
        let _ = write!(
            out,
            "<img src=\"data:{mime};base64,{}\" alt=\"\"{}>",
            base64(&datos),
            atributo_estilo(&css)
        );
    }
}

fn repeticiones(v: Option<&str>) -> usize {
    v.and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, MAX_REPETICIONES)
}

fn contiene_imagen(e: &Elemento) -> bool {
    e.buscar("draw:image").is_some()
}

fn columnas(tabla: &Elemento) -> Vec<&Elemento> {
    let mut v = Vec::new();
    for n in &tabla.hijos {
        if let Nodo::Elemento(e) = n {
            match e.nombre.as_str() {
                "table:table-column" => v.push(e),
                "table:table-columns"
                | "table:table-header-columns"
                | "table:table-column-group" => v.extend(columnas(e)),
                _ => {}
            }
        }
    }
    v
}

fn aplanar_filas(e: &Elemento, filas: &mut Vec<Nodo>) {
    for n in &e.hijos {
        if let Nodo::Elemento(h) = n {
            match h.nombre.as_str() {
                "table:table-row" => filas.push(n.clone()),
                "table:table-header-rows" | "table:table-rows" | "table:table-row-group" => {
                    aplanar_filas(h, filas)
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_con_entidades() {
        let r = analizar_xml(br#"<a x="1"><b>uno &amp; dos</b><c/>tres&#33;</a>"#).unwrap();
        let a = r.buscar("a").unwrap();
        assert_eq!(a.attr("x"), Some("1"));
        assert_eq!(texto_plano_elemento(a), "uno & dostres!");
    }

    #[test]
    fn css_seguro() {
        assert_eq!(valor_css("12pt"), Some("12pt".into()));
        assert_eq!(
            valor_css("0.06pt solid #000000"),
            Some("0.06pt solid #000000".into())
        );
        assert_eq!(valor_css("red\" onclick=\"x"), None);
        assert_eq!(valor_css("url(javascript:x)"), None);
    }
}
