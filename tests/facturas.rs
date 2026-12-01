//! Facturas, plantillas y conversión de Excel/ODT a plantilla (a través de la API).

mod comun;

use axum::http::{Method, StatusCode};
use comun::Cliente;
use serde_json::{Value, json};

fn fixture(nombre: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{nombre}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn factura(fecha: &str) -> Value {
    json!({
        "fecha": fecha,
        "cliente_nombre": "Ana <Ficticia>",
        "cliente_direccion": "Calle Falsa, 1\n00000 Ninguna",
        "irpf_pct": 15,
        "lineas": [
            { "concepto": "Clase práctica", "cantidad": 150, "precio_cent": 3333, "iva_pct": 21 },
            { "concepto": "Libro", "cantidad": 100, "precio_cent": 2500, "iva_pct": 4 }
        ]
    })
}

#[tokio::test]
async fn flujo_completo_de_facturas() {
    let c = Cliente::nuevo();

    // Emisor con serie propia.
    let (st, _) = c
        .json(
            Method::PUT,
            "/api/emisor",
            json!({ "nombre": "Autoescuela Ficticia", "nif": "b00000000", "serie": "a" }),
        )
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, e) = c.get_json("/api/emisor").await;
    assert_eq!(e["nif"], "B00000000");
    assert_eq!(e["serie"], "A");

    let (_, n) = c
        .get_json("/api/facturas/siguiente-numero?fecha=2026-03-01")
        .await;
    assert_eq!(n["numero"], "A2026-0001");

    // Dos facturas seguidas: números correlativos.
    let (st, r1) = c
        .json(Method::POST, "/api/facturas", factura("2026-03-01"))
        .await;
    assert_eq!(st, StatusCode::OK, "{r1}");
    assert_eq!(r1["numero"], "A2026-0001");
    let (_, r2) = c
        .json(Method::POST, "/api/facturas", factura("2026-03-02"))
        .await;
    assert_eq!(r2["numero"], "A2026-0002");
    // Otro año empieza de nuevo.
    let (_, r3) = c
        .json(Method::POST, "/api/facturas", factura("2027-01-02"))
        .await;
    assert_eq!(r3["numero"], "A2027-0001");

    let id = r1["id"].as_i64().unwrap();
    let (_, f) = c.get_json(&format!("/api/facturas/{id}")).await;
    // 1,5 × 33,33 = 50,00 (redondeo) + 25,00 = 75,00; IVA 10,50 + 1,00; IRPF 11,25.
    assert_eq!(f["totales"]["base_cent"], 7500);
    assert_eq!(f["totales"]["iva_cent"], 1150);
    assert_eq!(f["totales"]["irpf_cent"], 1125);
    assert_eq!(f["totales"]["total_cent"], 7525);
    assert_eq!(f["emisor"]["nombre"], "Autoescuela Ficticia");

    let (_, lista) = c.get_json("/api/facturas?anio=2026").await;
    assert_eq!(lista.as_array().unwrap().len(), 2);

    // HTML con la plantilla básica: datos escapados, saltos de línea y retención.
    let (st, html) = c
        .raw(
            Method::GET,
            &format!("/api/facturas/{id}/html"),
            comun::HOST,
            false,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("A2026-0001"));
    assert!(html.contains("Ana &lt;Ficticia&gt;"));
    assert!(html.contains("Calle Falsa, 1<br>00000 Ninguna"));
    assert!(html.contains("Retención IRPF 15 %"));
    assert!(html.contains("75,25 €"));
    assert!(!html.contains("{{"));
    assert!(!html.contains("imprimir.js"));
    let (_, html) = c
        .raw(
            Method::GET,
            &format!("/api/facturas/{id}/html?imprimir=1"),
            comun::HOST,
            false,
        )
        .await;
    assert!(String::from_utf8(html).unwrap().contains("/imprimir.js"));

    // Modificar sin cambiar de año conserva el número; cambiar de año da uno nuevo.
    let (st, _) = c
        .json(
            Method::PUT,
            &format!("/api/facturas/{id}"),
            factura("2026-04-01"),
        )
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, f) = c.get_json(&format!("/api/facturas/{id}")).await;
    assert_eq!(f["numero"], "A2026-0001");
    c.json(
        Method::PUT,
        &format!("/api/facturas/{id}"),
        factura("2027-05-01"),
    )
    .await;
    let (_, f) = c.get_json(&format!("/api/facturas/{id}")).await;
    assert_eq!(f["numero"], "A2027-0002");

    // Errores de validación.
    let mut mala = factura("2026-13-01");
    let (st, e) = c.json(Method::POST, "/api/facturas", mala.clone()).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(e["error"].as_str().unwrap().contains("fecha"));
    mala["fecha"] = json!("2026-01-01");
    mala["lineas"] = json!([]);
    let (st, e) = c.json(Method::POST, "/api/facturas", mala).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(e["error"].as_str().unwrap().contains("al menos una línea"));

    let (st, _) = c
        .raw(
            Method::DELETE,
            &format!("/api/facturas/{id}"),
            comun::HOST,
            true,
        )
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = c.get_json(&format!("/api/facturas/{id}")).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn plantillas_crud_y_vista_previa() {
    let c = Cliente::nuevo();
    let (_, lista) = c.get_json("/api/plantillas").await;
    assert_eq!(lista[0]["nombre"], "Básica");

    let (st, e) = c
        .json(
            Method::POST,
            "/api/plantillas",
            json!({ "nombre": "Rota", "html": "{{#lineas}} sin cerrar" }),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(e["error"].as_str().unwrap().contains("Falta cerrar"));

    let html =
        "<p>{{numero}}</p>{{#lineas}}<i>{{linea.concepto}}</i>{{/lineas}}<b>{{total}}</b>{{otro}}";
    let (st, r) = c
        .json(
            Method::POST,
            "/api/plantillas",
            json!({ "nombre": "Mínima", "html": html }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert!(r["avisos"][0].as_str().unwrap().contains("otro"));
    let id = r["id"].as_i64().unwrap();

    let (st, _) = c
        .json(
            Method::POST,
            "/api/plantillas",
            json!({ "nombre": "mínima", "html": html }),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "nombre repetido");

    let (_, v) = c
        .json(
            Method::POST,
            "/api/plantillas/vista-previa",
            json!({ "html": html }),
        )
        .await;
    let previa = v["html"].as_str().unwrap();
    assert!(previa.contains("<i>Matrícula</i>"));
    assert!(previa.contains("F2026-0001"));

    // Una factura con esta plantilla; al borrarla se usa la primera que quede.
    let mut f = factura("2026-06-01");
    f["plantilla_id"] = json!(id);
    let (_, r) = c.json(Method::POST, "/api/facturas", f).await;
    let fid = r["id"].as_i64().unwrap();
    let (_, h) = c
        .raw(
            Method::GET,
            &format!("/api/facturas/{fid}/html"),
            comun::HOST,
            false,
        )
        .await;
    assert!(
        String::from_utf8(h)
            .unwrap()
            .starts_with("<p>F2026-0001</p>")
    );
    c.raw(
        Method::DELETE,
        &format!("/api/plantillas/{id}"),
        comun::HOST,
        true,
    )
    .await;
    let (_, h) = c
        .raw(
            Method::GET,
            &format!("/api/facturas/{fid}/html"),
            comun::HOST,
            false,
        )
        .await;
    assert!(String::from_utf8(h).unwrap().contains("<!doctype html>"));

    let (_, m) = c.get_json("/api/plantillas/marcadores").await;
    assert!(
        m.as_array()
            .unwrap()
            .iter()
            .any(|x| x["nombre"] == "linea.concepto")
    );
}

#[tokio::test]
async fn convertir_excel_en_plantilla() {
    let c = Cliente::nuevo();
    let (st, r) = c
        .subir(
            "/api/plantillas/convertir",
            "plantilla_factura.xlsx",
            &fixture("plantilla_factura.xlsx"),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["origen"], "excel");
    assert_eq!(r["nombre"], "plantilla_factura");
    let html = r["html"].as_str().unwrap();
    // Título combinado en 5 columnas, en negrita y centrado.
    assert!(html.contains("colspan=\"5\""), "{html}");
    assert!(html.contains("font-weight:bold"));
    assert!(html.contains("text-align:center"));
    assert!(html.contains("background:#1F3A5F"));
    // La fila de las líneas va en su bloque, y la del IVA en el suyo.
    let a = html.find("{{#lineas}}").unwrap();
    let b = html.find("{{linea.concepto}}").unwrap();
    let z = html.find("{{/lineas}}").unwrap();
    assert!(a < b && b < z);
    assert!(html.contains("{{#desglose_iva}}"));
    assert!(html.contains("12,50"));
    assert!(
        html.contains("<td class=\"importe\">{{total}}</td>")
            || html.contains("class=\"importe\" style="),
        "{html}"
    );
    assert!(r["avisos"][0].as_str().unwrap().contains("2 hojas"));

    // Se puede guardar y usar tal cual.
    let (st, g) = c
        .json(
            Method::POST,
            "/api/plantillas",
            json!({ "nombre": r["nombre"], "html": html }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{g}");
    let (_, v) = c
        .json(
            Method::POST,
            "/api/plantillas/vista-previa",
            json!({ "html": html }),
        )
        .await;
    let previa = v["html"].as_str().unwrap();
    assert!(previa.contains("Material didáctico"));
    // Al convertir otra vez el mismo fichero, el nombre propuesto ya no choca.
    let (_, r2) = c
        .subir(
            "/api/plantillas/convertir",
            "plantilla_factura.xlsx",
            &fixture("plantilla_factura.xlsx"),
        )
        .await;
    assert_eq!(r2["nombre"], "plantilla_factura (2)");
    assert!(previa.contains("Autoescuela Ejemplo S.L."));
}

#[tokio::test]
async fn convertir_odt_en_plantilla() {
    let c = Cliente::nuevo();
    let (st, r) = c
        .subir(
            "/api/plantillas/convertir",
            "plantilla_factura.odt",
            &fixture("plantilla_factura.odt"),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["origen"], "odt");
    let html = r["html"].as_str().unwrap();
    // El marcador partido por un cambio de formato queda arreglado.
    assert!(html.contains("{{cliente_nombre}}"), "{html}");
    assert!(html.contains("<h1"));
    assert!(html.contains("Autoescuela Ficticia &amp; Asociados"));
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("colspan=\"2\""));
    assert!(html.contains("<br>"));
    assert!(html.contains("<footer>"));
    assert!(html.contains("{{#lineas}}"));
    assert!(
        html.contains("<li><p>Pago en {{vencimiento}}</p>"),
        "{html}"
    );
    assert_eq!(html.matches("{{#lineas}}").count(), 1, "{html}");
    let marcadores: Vec<&str> = r["marcadores"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m.as_str())
        .collect();
    for m in [
        "numero",
        "cliente_nombre",
        "lineas",
        "linea.concepto",
        "total",
        "emisor_email",
    ] {
        assert!(marcadores.contains(&m), "falta {m}: {marcadores:?}");
    }
    let (_, v) = c
        .json(
            Method::POST,
            "/api/plantillas/vista-previa",
            json!({ "html": html }),
        )
        .await;
    assert!(v["html"].as_str().unwrap().contains("Ana García Pérez"));
}

#[tokio::test]
async fn convertir_rechaza_otros_ficheros() {
    let c = Cliente::nuevo();
    let (st, e) = c
        .subir(
            "/api/plantillas/convertir",
            "extracto.csv",
            b"a;b;c\n1;2;3\n",
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(
        e["error"]
            .as_str()
            .unwrap()
            .contains("no se puede convertir")
    );
}
