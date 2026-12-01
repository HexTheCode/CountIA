//! Motor de plantillas HTML para las facturas.
//!
//! Sintaxis (un subconjunto de Mustache):
//!
//! - `{{nombre}}`: valor escapado para HTML; los saltos de línea pasan a `<br>`.
//! - `{{#lista}} … {{/lista}}`: repite el bloque por cada elemento (p. ej. `lineas`). Dentro, los
//!   campos del elemento llevan su prefijo (`{{linea.concepto}}`) y se siguen viendo los de fuera.
//!   Si el nombre es un texto, el bloque se muestra una vez cuando el texto no está vacío.
//! - `{{^nombre}} … {{/nombre}}`: el bloque se muestra solo si el valor está vacío (o no existe).
//!
//! No hay forma de meter HTML sin escapar desde los datos: todo lo que viene de la factura se
//! escapa. El HTML de la plantilla, en cambio, se copia tal cual.

use std::collections::{BTreeMap, BTreeSet};

/// Valor de un marcador.
#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Texto(String),
    Lista(Vec<Contexto>),
}

/// Valores disponibles en una plantilla.
pub type Contexto = BTreeMap<String, Valor>;

impl Valor {
    fn verdadero(&self) -> bool {
        match self {
            Valor::Texto(t) => !t.is_empty(),
            Valor::Lista(l) => !l.is_empty(),
        }
    }
}

impl From<&str> for Valor {
    fn from(s: &str) -> Self {
        Valor::Texto(s.to_string())
    }
}

impl From<String> for Valor {
    fn from(s: String) -> Self {
        Valor::Texto(s)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Nodo {
    Html(String),
    Variable(String),
    Seccion {
        nombre: String,
        invertida: bool,
        hijos: Vec<Nodo>,
    },
}

/// Plantilla ya analizada.
#[derive(Debug, Clone)]
pub struct Plantilla {
    nodos: Vec<Nodo>,
}

/// Escapa texto para meterlo en HTML.
pub fn escapar(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Como [`escapar`], pero los saltos de línea pasan a `<br>` (direcciones, notas…).
fn escapar_con_saltos(s: &str) -> String {
    escapar(s.trim_end())
        .replace("\r\n", "\n")
        .replace('\n', "<br>")
}

impl Plantilla {
    /// Analiza el texto de la plantilla. Los errores se explican en español para el usuario.
    pub fn analizar(texto: &str) -> Result<Self, String> {
        // Pila de secciones abiertas: (nombre, invertida, nodos hermanos anteriores).
        let mut pila: Vec<(String, bool, Vec<Nodo>)> = Vec::new();
        let mut actual: Vec<Nodo> = Vec::new();
        let mut resto = texto;
        while let Some(i) = resto.find("{{") {
            if i > 0 {
                actual.push(Nodo::Html(resto[..i].to_string()));
            }
            let tras = &resto[i + 2..];
            let Some(fin) = tras.find("}}") else {
                return Err(format!(
                    "Hay un «{{{{» sin su «}}}}» de cierre cerca de: «{}»",
                    recortar(&resto[i..])
                ));
            };
            let dentro = tras[..fin].trim();
            resto = &tras[fin + 2..];
            if let Some(nombre) = dentro.strip_prefix('#').or(dentro.strip_prefix('^')) {
                let nombre = validar_nombre(nombre)?;
                let invertida = dentro.starts_with('^');
                pila.push((nombre, invertida, std::mem::take(&mut actual)));
            } else if let Some(nombre) = dentro.strip_prefix('/') {
                let nombre = validar_nombre(nombre)?;
                let Some((abierta, invertida, hermanos)) = pila.pop() else {
                    return Err(format!(
                        "Se cierra el bloque «{nombre}» con {{{{/{nombre}}}}} pero no se había abierto"
                    ));
                };
                if abierta != nombre {
                    return Err(format!(
                        "El bloque «{abierta}» se cierra con {{{{/{nombre}}}}}; debería ser {{{{/{abierta}}}}}"
                    ));
                }
                let hijos = std::mem::replace(&mut actual, hermanos);
                actual.push(Nodo::Seccion {
                    nombre,
                    invertida,
                    hijos,
                });
            } else if dentro.starts_with('!') {
                // Comentario: no se muestra.
            } else {
                actual.push(Nodo::Variable(validar_nombre(dentro)?));
            }
        }
        if !resto.is_empty() {
            actual.push(Nodo::Html(resto.to_string()));
        }
        if let Some((nombre, _, _)) = pila.pop() {
            return Err(format!(
                "Falta cerrar el bloque «{nombre}» con {{{{/{nombre}}}}}"
            ));
        }
        Ok(Self { nodos: actual })
    }

    /// Rellena la plantilla con los valores del contexto.
    pub fn rellenar(&self, contexto: &Contexto) -> String {
        let mut out = String::new();
        let mut pila = vec![contexto];
        pintar(&self.nodos, &mut pila, &mut out);
        out
    }

    /// Nombres de todos los marcadores usados (variables y bloques).
    pub fn marcadores(&self) -> BTreeSet<String> {
        fn recoger(nodos: &[Nodo], out: &mut BTreeSet<String>) {
            for n in nodos {
                match n {
                    Nodo::Html(_) => {}
                    Nodo::Variable(v) => {
                        out.insert(v.clone());
                    }
                    Nodo::Seccion { nombre, hijos, .. } => {
                        out.insert(nombre.clone());
                        recoger(hijos, out);
                    }
                }
            }
        }
        let mut out = BTreeSet::new();
        recoger(&self.nodos, &mut out);
        out
    }
}

fn recortar(s: &str) -> String {
    let corto: String = s.chars().take(40).collect();
    corto.replace('\n', " ")
}

fn validar_nombre(nombre: &str) -> Result<String, String> {
    let nombre = nombre.trim();
    let valido = !nombre.is_empty()
        && nombre
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if valido {
        Ok(nombre.to_string())
    } else {
        Err(format!(
            "«{}» no es un marcador válido: usa solo letras sin tildes, números, «_» y «.»",
            recortar(nombre)
        ))
    }
}

fn buscar<'a>(pila: &[&'a Contexto], nombre: &str) -> Option<&'a Valor> {
    pila.iter().rev().find_map(|c| c.get(nombre))
}

fn pintar<'a>(nodos: &'a [Nodo], pila: &mut Vec<&'a Contexto>, out: &mut String) {
    for n in nodos {
        match n {
            Nodo::Html(h) => out.push_str(h),
            Nodo::Variable(v) => {
                if let Some(Valor::Texto(t)) = buscar(pila, v) {
                    out.push_str(&escapar_con_saltos(t));
                }
            }
            Nodo::Seccion {
                nombre,
                invertida,
                hijos,
            } => {
                let valor = buscar(pila, nombre);
                let verdadero = valor.is_some_and(Valor::verdadero);
                if *invertida {
                    if !verdadero {
                        pintar(hijos, pila, out);
                    }
                    continue;
                }
                match valor {
                    Some(Valor::Lista(elementos)) => {
                        for e in elementos {
                            pila.push(e);
                            pintar(hijos, pila, out);
                            pila.pop();
                        }
                    }
                    Some(Valor::Texto(_)) if verdadero => pintar(hijos, pila, out),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(pares: &[(&str, Valor)]) -> Contexto {
        pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn variables_escapadas() {
        let p = Plantilla::analizar("<b>{{ nombre }}</b> {{falta}}").unwrap();
        let c = ctx(&[("nombre", "Ana & <Luis>\nCalle 1".into())]);
        assert_eq!(p.rellenar(&c), "<b>Ana &amp; &lt;Luis&gt;<br>Calle 1</b> ");
    }

    #[test]
    fn listas_y_condiciones() {
        let p = Plantilla::analizar(
            "{{#lineas}}[{{linea.concepto}} de {{cliente}}]{{/lineas}}\
             {{#notas}}N:{{notas}}{{/notas}}{{^notas}}sin notas{{/notas}}",
        )
        .unwrap();
        let lineas = vec![
            ctx(&[("linea.concepto", "Clase".into())]),
            ctx(&[("linea.concepto", "Tasa".into())]),
        ];
        let c = ctx(&[
            ("lineas", Valor::Lista(lineas)),
            ("cliente", "Eva".into()),
            ("notas", "".into()),
        ]);
        assert_eq!(p.rellenar(&c), "[Clase de Eva][Tasa de Eva]sin notas");
        let mut c2 = c.clone();
        c2.insert("notas".into(), "pagado".into());
        assert!(p.rellenar(&c2).ends_with("N:pagado"));
        let m = p.marcadores();
        assert!(m.contains("linea.concepto") && m.contains("lineas") && m.contains("notas"));
    }

    #[test]
    fn errores_claros() {
        assert!(
            Plantilla::analizar("{{#lineas}}x")
                .unwrap_err()
                .contains("Falta cerrar")
        );
        assert!(
            Plantilla::analizar("{{#a}}{{/b}}")
                .unwrap_err()
                .contains("debería ser")
        );
        assert!(
            Plantilla::analizar("{{/a}}")
                .unwrap_err()
                .contains("no se había abierto")
        );
        assert!(
            Plantilla::analizar("{{ abc")
                .unwrap_err()
                .contains("cierre")
        );
        assert!(
            Plantilla::analizar("{{año}}")
                .unwrap_err()
                .contains("no es un marcador")
        );
        // Los comentarios no se muestran; CSS con llaves simples no molesta.
        let p = Plantilla::analizar("{{! nota }}a{b:1}").unwrap();
        assert_eq!(p.rellenar(&Contexto::new()), "a{b:1}");
    }
}
