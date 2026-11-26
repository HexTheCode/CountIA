//! Tests de clasificación sobre la BD con las reglas iniciales de la migración.

use countia::categorias::{self, DatosCategoria};
use countia::db::Db;
use countia::importar::analizar;
use countia::importar::guardar::guardar;
use countia::importar::perfil::Perfil;
use countia::reglas::{self, Motor, Regla, Signo, TipoPatron};
use rusqlite::Connection;

fn importar_generico(conn: &mut Connection) {
    let bytes = std::fs::read(format!(
        "{}/tests/fixtures/generico_utf8.csv",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let a = analizar(&bytes, &[Perfil::generico()]).unwrap();
    let motor = Motor::cargar(conn).unwrap();
    guardar(conn, "generico_utf8.csv", "sha", &a, &|c, i| {
        motor.clasificar(c, i)
    })
    .unwrap();
}

/// (concepto, nombre de categoría o "Sin clasificar", origen)
fn clasificacion(conn: &Connection) -> Vec<(String, String, String)> {
    let mut st = conn
        .prepare(
            "SELECT m.concepto, COALESCE(c.nombre, 'Sin clasificar'), m.origen_categoria
             FROM movimientos m LEFT JOIN categorias c ON c.id = m.categoria_id ORDER BY m.id",
        )
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn reglas_iniciales_clasifican_el_extracto() {
    let db = Db::en_memoria().unwrap();
    let mut conn = db.bloquear();
    importar_generico(&mut conn);
    let cats: Vec<String> = clasificacion(&conn).into_iter().map(|x| x.1).collect();
    assert_eq!(
        cats,
        [
            "Tasas DGT",
            "Bizum",
            "Ingreso en cajero",
            "Transferencias recibidas",
            "Recibos y domiciliaciones",
            "Comisiones bancarias",
            "TPV / tarjeta",
            "Transferencias emitidas",
            "Tasas DGT",
            "TPV / tarjeta",
            "Bizum",
            "Sin clasificar", // REINTEGRO CAJERO: la regla CAJERO es solo para ingresos
            "Sin clasificar",
        ]
    );
}

#[test]
fn manual_tiene_prioridad_y_sobrevive_a_reaplicar() {
    let db = Db::en_memoria().unwrap();
    let mut conn = db.bloquear();
    importar_generico(&mut conn);

    let id_reintegro: i64 = conn
        .query_row(
            "SELECT id FROM movimientos WHERE concepto = 'REINTEGRO CAJERO'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let id_bizum: i64 = conn
        .query_row(
            "SELECT id FROM movimientos WHERE concepto LIKE 'BIZUM DE%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let otros = categorias::crear(
        &conn,
        &DatosCategoria {
            nombre: "Caja".into(),
            color: "#123456".into(),
        },
    )
    .unwrap();
    // A mano: el reintegro a "Caja" y el Bizum a "Sin clasificar".
    assert!(reglas::clasificar_a_mano(&conn, id_reintegro, Some(otros)).unwrap());
    assert!(reglas::clasificar_a_mano(&conn, id_bizum, None).unwrap());

    // Nueva regla que afectaría a ambos: no debe tocar los manuales.
    reglas::crear(
        &conn,
        &Regla {
            id: 0,
            tipo: TipoPatron::Contiene,
            patron: "VARIOS".into(),
            signo: Signo::Ambos,
            categoria_id: otros,
            prioridad: 500,
            activa: true,
        },
    )
    .unwrap();
    reglas::crear(
        &conn,
        &Regla {
            id: 0,
            tipo: TipoPatron::Regex,
            patron: "^(BIZUM|REINTEGRO)".into(),
            signo: Signo::Ambos,
            categoria_id: 7,
            prioridad: 600,
            activa: true,
        },
    )
    .unwrap();
    let cambiados = reglas::reaplicar(&mut conn).unwrap();
    // Cambian: "VARIOS SIN CATEGORÍA" → Caja y "BIZUM A MARIO" → Comisiones.
    assert_eq!(cambiados, 2);

    let c = clasificacion(&conn);
    let buscar = |p: &str| c.iter().find(|x| x.0.starts_with(p)).unwrap().clone();
    assert_eq!(buscar("REINTEGRO").1, "Caja");
    assert_eq!(buscar("REINTEGRO").2, "manual");
    assert_eq!(buscar("BIZUM DE").1, "Sin clasificar");
    assert_eq!(buscar("BIZUM A").1, "Comisiones bancarias");
    assert_eq!(buscar("VARIOS").1, "Caja");

    // Volver a automático aplica las reglas actuales.
    assert!(reglas::volver_a_automatico(&conn, id_bizum).unwrap());
    let c = clasificacion(&conn);
    let bizum = c.iter().find(|x| x.0.starts_with("BIZUM DE")).unwrap();
    assert_eq!(
        (bizum.1.as_str(), bizum.2.as_str()),
        ("Comisiones bancarias", "auto")
    );
}

#[test]
fn validaciones_de_reglas_y_categorias() {
    let db = Db::en_memoria().unwrap();
    let conn = db.bloquear();
    let mala = Regla {
        id: 0,
        tipo: TipoPatron::Regex,
        patron: "([".into(),
        signo: Signo::Ambos,
        categoria_id: 1,
        prioridad: 1,
        activa: true,
    };
    assert!(reglas::crear(&conn, &mala).is_err());
    let sin_cat = Regla {
        tipo: TipoPatron::Contiene,
        patron: "X".into(),
        categoria_id: 999,
        ..mala
    };
    assert!(reglas::crear(&conn, &sin_cat).is_err());

    let dup = DatosCategoria {
        nombre: "bizum".into(),
        color: "#000000".into(),
    };
    let e = categorias::crear(&conn, &dup).unwrap_err();
    assert!(e.to_string().contains("Ya existe"));
    let reservado = DatosCategoria {
        nombre: "Sin clasificar".into(),
        color: "#000000".into(),
    };
    assert!(categorias::crear(&conn, &reservado).is_err());

    // Borrar una categoría borra sus reglas.
    let antes = reglas::listar(&conn).unwrap().len();
    assert!(categorias::borrar(&conn, 1).unwrap());
    assert_eq!(reglas::listar(&conn).unwrap().len(), antes - 4);
}
