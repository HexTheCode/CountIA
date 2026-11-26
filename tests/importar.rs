//! Tests del importador con los extractos ficticios de `tests/fixtures/`.

use countia::db::Db;
use countia::importar::guardar::{Resultado, contar_existentes, guardar};
use countia::importar::perfil::Perfil;
use countia::importar::{Analisis, Formato, analizar};

fn fixture(nombre: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{nombre}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn leer(nombre: &str) -> Analisis {
    analizar(&fixture(nombre), &[Perfil::generico()]).unwrap_or_else(|e| panic!("{nombre}: {e}"))
}

fn importar(db: &Db, nombre: &str) -> Resultado {
    let a = leer(nombre);
    let mut conn = db.bloquear();
    guardar(&mut conn, nombre, "sha", &a, &|_, _| None).unwrap()
}

fn total_movimientos(db: &Db) -> i64 {
    db.bloquear()
        .query_row("SELECT COUNT(*) FROM movimientos", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn generico_utf8_con_cabecera_y_pie() {
    let a = leer("generico_utf8.csv");
    assert_eq!(a.formato, Formato::Csv);
    assert_eq!(a.codificacion, "UTF-8");
    assert_eq!(a.movimientos.len(), 13);
    assert!(a.errores.is_empty(), "{:?}", a.errores);
    let m = &a.movimientos[4];
    assert_eq!(m.fecha.to_string(), "2026-11-06");
    assert_eq!(m.concepto, "RECIBO SEGURO VEHÍCULO AUTOESCUELA");
    assert_eq!(m.importe_cent, -124560);
    assert_eq!(m.saldo_cent, Some(482553));
    assert_eq!(m.fila, 11);
}

#[test]
fn mismas_huellas_en_todas_las_codificaciones_y_formatos() {
    let base = leer("generico_utf8.csv");
    for (nombre, cod) in [
        ("generico_bom.csv", "UTF-8 con BOM"),
        ("banco_1252.csv", "Windows-1252"),
        ("cargo_abono.csv", "UTF-8"),
        ("extracto_latin1.xml", "Windows-1252"),
    ] {
        let a = leer(nombre);
        assert_eq!(a.codificacion, cod, "{nombre}");
        assert!(a.errores.is_empty(), "{nombre}: {:?}", a.errores);
        assert_eq!(a.movimientos.len(), base.movimientos.len(), "{nombre}");
        for (x, y) in a.movimientos.iter().zip(&base.movimientos) {
            assert_eq!(
                (x.fecha, &x.concepto, x.importe_cent, x.saldo_cent),
                (y.fecha, &y.concepto, y.importe_cent, y.saldo_cent),
                "{nombre}"
            );
            assert_eq!(x.huella, y.huella, "{nombre}");
        }
    }
}

#[test]
fn camt053() {
    let a = leer("camt053.xml");
    assert_eq!(a.formato, Formato::Xml);
    assert_eq!(a.movimientos.len(), 3);
    let m = &a.movimientos[0];
    assert_eq!(m.fecha.to_string(), "2026-11-03");
    assert_eq!(m.concepto, "TASA DGT MODELO 791 EXAMEN PRACTICO");
    assert_eq!(m.importe_cent, -2887);
    assert_eq!(m.saldo_cent, None);
    assert_eq!(a.movimientos[1].importe_cent, 15000);
    assert_eq!(a.movimientos[2].importe_cent, -124560);
}

#[test]
fn filas_con_error_indican_fila_y_motivo() {
    let a = leer("con_errores.csv");
    assert_eq!(a.movimientos.len(), 2);
    assert_eq!(a.movimientos[1].concepto, "(sin concepto)");
    let errores: Vec<(usize, &str)> = a
        .errores
        .iter()
        .map(|e| (e.fila, e.motivo.as_str()))
        .collect();
    assert_eq!(errores.len(), 4, "{errores:?}");
    assert_eq!(errores[0].0, 3);
    assert!(errores[0].1.contains("importe no válido"));
    assert_eq!(errores[1].0, 4);
    assert!(errores[1].1.contains("fecha no válida"));
    assert_eq!(errores[2].0, 5);
    assert!(errores[2].1.contains("saldo"));
    assert_eq!(errores[3].0, 7);
    assert!(errores[3].1.contains("decimales"));
}

#[test]
fn reimportar_no_duplica() {
    let db = Db::en_memoria().unwrap();
    let r = importar(&db, "generico_utf8.csv");
    assert_eq!((r.nuevos, r.duplicados), (13, 0));
    let r = importar(&db, "generico_utf8.csv");
    assert_eq!((r.nuevos, r.duplicados), (0, 13));
    // El mismo extracto en otra codificación o formato tampoco duplica.
    for f in ["banco_1252.csv", "cargo_abono.csv", "extracto_latin1.xml"] {
        let r = importar(&db, f);
        assert_eq!((r.nuevos, r.duplicados), (0, 13), "{f}");
    }
    assert_eq!(total_movimientos(&db), 13);
    let n: i64 = db
        .bloquear()
        .query_row("SELECT COUNT(*) FROM importaciones", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 5);
}

#[test]
fn extractos_solapados() {
    let db = Db::en_memoria().unwrap();
    let r = importar(&db, "solapado_1.csv");
    assert_eq!((r.nuevos, r.duplicados), (8, 0));

    let a = leer("solapado_2.csv");
    assert_eq!(
        contar_existentes(&db.bloquear(), &a.movimientos).unwrap(),
        3
    );
    let r = importar(&db, "solapado_2.csv");
    assert_eq!((r.nuevos, r.duplicados), (5, 3));
    assert_eq!(total_movimientos(&db), 13);
}

#[test]
fn movimientos_identicos_sin_saldo_se_conservan() {
    let db = Db::en_memoria().unwrap();
    let r = importar(&db, "identicos_sin_saldo.csv");
    assert_eq!((r.nuevos, r.duplicados), (3, 0));
    let r = importar(&db, "identicos_sin_saldo.csv");
    assert_eq!((r.nuevos, r.duplicados), (0, 3));
    assert_eq!(total_movimientos(&db), 3);
}

#[test]
fn errores_se_registran() {
    let db = Db::en_memoria().unwrap();
    let r = importar(&db, "con_errores.csv");
    assert_eq!(r.errores.len(), 4);
    let n: i64 = db
        .bloquear()
        .query_row("SELECT COUNT(*) FROM importacion_errores", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 4);
}

#[test]
fn ficheros_no_validos() {
    let g = [Perfil::generico()];
    assert!(analizar(b"", &g).is_err());
    assert!(analizar(b"   \n", &g).is_err());
    assert!(analizar(b"esto no es un extracto\nni nada parecido\n", &g).is_err());
    assert!(analizar(b"<html><body>hola</body></html>", &g).is_err());
    assert!(analizar(&[0xFF, 0x00, 0x13, 0x88, 0x01], &g).is_err());
}
