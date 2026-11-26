//! Tests de integración de la API (sin abrir puertos: se usa el router directamente).

mod comun;

use axum::http::{Method, StatusCode};
use comun::Cliente;

#[tokio::test]
async fn salud_y_estaticos() {
    let c = Cliente::nuevo();
    let (st, v) = c.get_json("/api/salud").await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["app"], "CountIA");

    let (st, cuerpo) = c.raw(Method::GET, "/", "127.0.0.1:8787", false).await;
    assert_eq!(st, StatusCode::OK);
    assert!(String::from_utf8_lossy(&cuerpo).contains("<title>CountIA</title>"));
}

#[tokio::test]
async fn seguridad_host_y_csrf() {
    let c = Cliente::nuevo();
    let (st, _) = c
        .raw(Method::GET, "/api/salud", "evil.com:8787", false)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = c
        .raw(Method::POST, "/api/salud", "127.0.0.1:8787", false)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

fn fixture(nombre: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{nombre}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

async fn importar(c: &Cliente, nombre: &str) -> serde_json::Value {
    let (st, prev) = c
        .subir("/api/importar/previsualizar", nombre, &fixture(nombre))
        .await;
    assert_eq!(st, StatusCode::OK, "{prev}");
    let (st, r) = c
        .json(
            Method::POST,
            "/api/importar/confirmar",
            serde_json::json!({ "token": prev["token"] }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    r
}

#[tokio::test]
async fn flujo_de_importacion() {
    let c = Cliente::nuevo();
    let (st, prev) = c
        .subir(
            "/api/importar/previsualizar",
            "banco_1252.csv",
            &fixture("banco_1252.csv"),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{prev}");
    assert_eq!(prev["codificacion"], "Windows-1252");
    assert_eq!(prev["movimientos"], 13);
    assert_eq!(prev["nuevos"], 13);
    assert_eq!(prev["filas"][0]["categoria"], "Tasas DGT");
    assert_eq!(
        prev["filas"][0]["concepto"],
        "TASA DGT MODELO 791 EXAMEN PRÁCTICO"
    );

    let (st, r) = c
        .json(
            Method::POST,
            "/api/importar/confirmar",
            serde_json::json!({ "token": prev["token"] }),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        (r["nuevos"].as_u64(), r["duplicados"].as_u64()),
        (Some(13), Some(0))
    );

    // El token no se puede reutilizar.
    let (st, r) = c
        .json(
            Method::POST,
            "/api/importar/confirmar",
            serde_json::json!({ "token": prev["token"] }),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(r["error"].as_str().unwrap().contains("caducado"));

    // La vista previa de un extracto solapado marca los duplicados.
    let (_, prev) = c
        .subir(
            "/api/importar/previsualizar",
            "generico_utf8.csv",
            &fixture("generico_utf8.csv"),
        )
        .await;
    assert_eq!(
        (prev["nuevos"].as_u64(), prev["duplicados"].as_u64()),
        (Some(0), Some(13))
    );
    assert_eq!(prev["filas"][0]["duplicado"], true);

    let (_, h) = c.get_json("/api/importaciones").await;
    assert_eq!(h.as_array().unwrap().len(), 1);

    let r = importar(&c, "con_errores.csv").await;
    assert_eq!(r["errores"].as_array().unwrap().len(), 4);
    let id = r["importacion_id"].as_i64().unwrap();
    let (_, e) = c
        .get_json(&format!("/api/importaciones/{id}/errores"))
        .await;
    assert_eq!(e[0]["fila"], 3);

    let (st, r) = c
        .subir("/api/importar/previsualizar", "x.txt", b"hola que tal")
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(r["error"].as_str().unwrap().contains("No se ha encontrado"));
}

#[tokio::test]
async fn filtros_paginacion_y_totales() {
    let c = Cliente::nuevo();
    importar(&c, "generico_utf8.csv").await;

    let (_, p) = c.get_json("/api/movimientos?tam=5").await;
    assert_eq!(p["total"], 13);
    assert_eq!(p["paginas"], 3);
    assert_eq!(p["filas"].as_array().unwrap().len(), 5);
    assert_eq!(p["filas"][0]["fecha"], "2026-11-15"); // por defecto, fecha descendente
    assert_eq!(p["ingresos_cent"], 158050);
    assert_eq!(p["gastos_cent"], -189082);
    assert_eq!(p["neto_cent"], 158050 - 189082);

    let (_, p) = c
        .get_json("/api/movimientos?desde=2026-11-05&hasta=2026-11-10&orden=importe&dir=asc")
        .await;
    let imp: Vec<i64> = p["filas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["importe_cent"].as_i64().unwrap())
        .collect();
    assert_eq!(imp, [-124560, -1200, 35000, 48050]);

    let (_, p) = c.get_json("/api/movimientos?tipo=ingreso").await;
    assert_eq!(p["total"], 4);
    let (_, p) = c.get_json("/api/movimientos?categoria=sin").await;
    assert_eq!(p["total"], 2);
    let (_, p) = c.get_json("/api/movimientos?categoria=1").await;
    assert_eq!(p["total"], 2);
    // Búsqueda sin tildes ni mayúsculas, y por importe.
    let (_, p) = c.get_json("/api/movimientos?q=trafico").await;
    assert_eq!(p["total"], 1);
    let (_, p) = c.get_json("/api/movimientos?q=1.245%2C60").await;
    assert_eq!(p["total"], 1);
    let (_, p) = c.get_json("/api/movimientos?q=%25").await;
    assert_eq!(p["total"], 0);

    let (st, _) = c.get_json("/api/movimientos?desde=31/12/2026").await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn reclasificar_y_reglas() {
    let c = Cliente::nuevo();
    importar(&c, "generico_utf8.csv").await;
    let (_, p) = c.get_json("/api/movimientos?q=REINTEGRO").await;
    let id = p["filas"][0]["id"].as_i64().unwrap();
    assert!(p["filas"][0]["categoria"].is_null());

    let (st, f) = c
        .json(
            Method::PATCH,
            &format!("/api/movimientos/{id}"),
            serde_json::json!({ "categoria": 3, "nota": "  sacado para caja  " }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{f}");
    assert_eq!(f["categoria"], "Ingreso en cajero");
    assert_eq!(f["origen"], "manual");
    assert_eq!(f["nota"], "sacado para caja");

    let (_, r) = c
        .json(Method::POST, "/api/reglas/reaplicar", serde_json::json!({}))
        .await;
    assert_eq!(r["cambiados"], 0);
    let (_, f) = c
        .json(
            Method::PATCH,
            &format!("/api/movimientos/{id}"),
            serde_json::json!({ "categoria": "auto" }),
        )
        .await;
    assert!(f["categoria"].is_null());
    assert_eq!(f["origen"], "auto");

    // Nueva categoría + regla, probar y reaplicar.
    let (st, cat) = c
        .json(
            Method::POST,
            "/api/categorias",
            serde_json::json!({ "nombre": "Efectivo", "color": "#00AA00" }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{cat}");
    let cat_id = cat["id"].as_i64().unwrap();
    let (st, r) = c
        .json(
            Method::POST,
            "/api/reglas",
            serde_json::json!({ "tipo": "empieza", "patron": "reintegro", "signo": "gasto",
                                "categoria_id": cat_id, "prioridad": 300, "activa": true }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let (_, pr) = c
        .json(
            Method::POST,
            "/api/reglas/probar",
            serde_json::json!({ "concepto": "Reintegro cajero", "importe_cent": -100 }),
        )
        .await;
    assert_eq!(pr["categoria"], "Efectivo");
    let (_, r) = c
        .json(Method::POST, "/api/reglas/reaplicar", serde_json::json!({}))
        .await;
    assert_eq!(r["cambiados"], 1);

    let (st, r) = c
        .json(
            Method::POST,
            "/api/reglas",
            serde_json::json!({ "tipo": "regex", "patron": "(", "signo": "ambos",
                                "categoria_id": cat_id, "prioridad": 1, "activa": true }),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(r["error"].as_str().unwrap().contains("expresión regular"));

    let (st, _) = c
        .json(
            Method::PATCH,
            "/api/movimientos/99999",
            serde_json::json!({ "categoria": "sin" }),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = c
        .json(
            Method::DELETE,
            &format!("/api/categorias/{cat_id}"),
            serde_json::json!({}),
        )
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn resumen_y_exportacion() {
    let c = Cliente::nuevo();
    importar(&c, "generico_utf8.csv").await;
    importar(&c, "con_errores.csv").await;

    let (st, r) = c
        .get_json("/api/resumen?desde=2026-11-01&hasta=2026-11-30")
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["totales"]["n"], 15);
    assert_eq!(r["totales"]["ingresos_cent"], 158050 + 1700);
    let cats = r["por_categoria"].as_array().unwrap();
    let dgt = cats.iter().find(|c| c["nombre"] == "Tasas DGT").unwrap();
    assert_eq!(dgt["gastos_cent"], -2887 - 9405);
    assert_eq!(dgt["n"], 2);
    let sin = cats.iter().find(|c| c["categoria_id"].is_null()).unwrap();
    assert_eq!(sin["nombre"], "Sin clasificar");
    assert_eq!(sin["n"], 4);
    assert_eq!(r["por_mes"].as_array().unwrap().len(), 1);
    assert_eq!(r["por_mes"][0]["mes"], "2026-11");
    let suma: i64 = r["matriz"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["neto_cent"].as_i64().unwrap())
        .sum();
    assert_eq!(suma, r["totales"]["neto_cent"].as_i64().unwrap());

    let (st, cuerpo) = c
        .raw(
            Method::GET,
            "/api/movimientos/exportar.csv?categoria=1",
            comun::HOST,
            false,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    assert!(cuerpo.starts_with(&[0xEF, 0xBB, 0xBF]));
    let texto = String::from_utf8(cuerpo[3..].to_vec()).unwrap();
    let lineas: Vec<&str> = texto.lines().collect();
    assert_eq!(
        lineas[0],
        "Fecha;Concepto;Categoría;Importe;Saldo;Clasificación;Nota"
    );
    assert_eq!(
        lineas[1],
        "03/11/2026;TASA DGT MODELO 791 EXAMEN PRÁCTICO;Tasas DGT;-28,87;4971,13;Automática;"
    );
    assert_eq!(lineas.len(), 3);
}

#[tokio::test]
async fn ajustes_copias_y_perfiles() {
    let c = Cliente::nuevo();
    let (_, a) = c.get_json("/api/ajustes").await;
    assert_eq!(a["puerto"], 8787);
    assert_eq!(a["reinicio_pendiente"], false);

    let (st, a) = c
        .json(
            Method::PUT,
            "/api/ajustes",
            serde_json::json!({ "puerto": 9000, "abrir_navegador": false }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{a}");
    assert_eq!(a["reinicio_pendiente"], true);
    let guardado = std::fs::read_to_string(&c.estado.rutas.config).unwrap();
    assert!(guardado.contains("puerto = 9000"));
    let (st, _) = c
        .json(
            Method::PUT,
            "/api/ajustes",
            serde_json::json!({ "puerto": 80 }),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, cuerpo) = c
        .raw(Method::GET, "/api/copias/exportar", comun::HOST, false)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert!(cuerpo.starts_with(b"SQLite format 3\0"));

    // Perfil con columnas fijas para un banco inventado sin cabecera.
    let (st, p) = c
        .json(
            Method::POST,
            "/api/perfiles",
            serde_json::json!({ "nombre": "Banco Inventado", "formato": "csv", "config": {
                "separador": "|", "decimal": "coma",
                "columnas": { "fecha": 1, "concepto": 2, "importe": 3 } } }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{p}");
    let (_, prev) = c
        .subir(
            "/api/importar/previsualizar",
            "raro.txt",
            "03/11/2026|BIZUM DE ANA|12,50\n04/11/2026|TASA DGT|-28,87\n".as_bytes(),
        )
        .await;
    assert_eq!(prev["perfil"], "Banco Inventado", "{prev}");
    assert_eq!(prev["movimientos"], 2);

    let (st, r) = c
        .json(
            Method::POST,
            "/api/perfiles",
            serde_json::json!({ "nombre": "Malo", "formato": "csv", "config": { "separdor": ";" } }),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert!(r["error"].as_str().unwrap().contains("separdor"));

    let (_, lista) = c.get_json("/api/perfiles").await;
    let nombres: Vec<&str> = lista
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["nombre"].as_str().unwrap())
        .collect();
    assert_eq!(
        nombres,
        [
            "Genérico (detección automática)",
            "Kutxabank (Excel)",
            "Banco Inventado"
        ]
    );
}

#[tokio::test]
async fn http2_sin_cabecera_host_usa_authority() {
    let c = Cliente::nuevo();
    let req = |uri: &str| {
        axum::http::Request::builder()
            .uri(uri)
            .body(axum::body::Body::empty())
            .unwrap()
    };
    let (st, _) = c.enviar(req("https://127.0.0.1:8787/api/salud")).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = c.enviar(req("https://evil.com:8787/api/salud")).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn importar_excel_de_kutxabank() {
    let c = Cliente::nuevo();
    let (st, prev) = c
        .subir(
            "/api/importar/previsualizar",
            "kutxabank.xls",
            &fixture("kutxabank.xls"),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{prev}");
    assert_eq!(prev["formato"], "excel");
    assert_eq!(prev["perfil"], "Kutxabank (Excel)");
    assert_eq!(prev["movimientos"], 10);
    // Las abreviaturas de Kutxabank se clasifican con las reglas iniciales.
    let categoria = |concepto: &str| {
        prev["filas"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["concepto"].as_str().unwrap().starts_with(concepto))
            .map(|f| f["categoria"].clone())
            .unwrap()
    };
    assert_eq!(categoria("TARJ.CRDTO"), "TPV / tarjeta");
    assert_eq!(categoria("IMPUESTO DE HACIENDA TASAS"), "Tasas DGT");
    assert_eq!(categoria("ENVIO BIZUM"), "Bizum");
    assert_eq!(categoria("ING.CAJERO"), "Ingreso en cajero");
    assert_eq!(categoria("OP.NET"), "Transferencias emitidas");
    assert_eq!(categoria("TRASPASO"), "Transferencias emitidas");
    assert_eq!(categoria("TRANSF."), "Transferencias recibidas");

    let (st, r) = c
        .json(
            Method::POST,
            "/api/importar/confirmar",
            serde_json::json!({ "token": prev["token"] }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let (_, lista) = c.get_json("/api/importaciones").await;
    assert_eq!(lista[0]["formato"], "excel");
}
