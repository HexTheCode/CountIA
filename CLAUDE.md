# CountIA

Contabilidad local para una autoescuela. Importa extractos bancarios (CSV/XML), clasifica los
movimientos por reglas y los muestra en una web local. Es un único `.exe` en Rust para Windows 10
(se desarrolla en Linux). El usuario final no es técnico: la interfaz y los mensajes van en español
claro y con letra grande.

## Comandos

```bash
cargo build                                   # compilar
cargo test                                    # tests unitarios + integración (tests/)
cargo clippy --all-targets -- -D warnings     # debe quedar limpio
cargo fmt                                     # formatear antes de cada commit
COUNTIA_DATA_DIR=dev-data cargo run           # arrancar con datos de desarrollo (dev-data/ está en .gitignore)
python3 scripts/generar-icono.py              # regenerar el icono provisional (requiere Pillow)
node --check web/app.js web/grafico.js web/vistas/*.js   # comprobar la sintaxis del JS
```

Variables de entorno:
- `COUNTIA_DATA_DIR`: carpeta de datos alternativa (por defecto `%APPDATA%\CountIA` o `~/.local/share/CountIA`).
- `COUNTIA_LOG`: filtro de `tracing` (por defecto `info`; p. ej. `COUNTIA_LOG=debug`).

En modo debug, `rust-embed` lee `web/` del disco: los cambios del frontend se ven al recargar sin recompilar.
En release, el frontend va embebido en el binario.

## Arquitectura

Biblioteca (`src/lib.rs`) más un binario fino (`src/main.rs`), para que `tests/` pueda usar todo.

| Módulo | Qué hace |
|---|---|
| `app.rs` | Línea de comandos (`--install`, `--uninstall`), instancia única (bloqueo de `countia.lock`), copia diaria antes de abrir la BD, runtime de tokio, HTTP/HTTPS y apagado ordenado (canal `watch`). |
| `paths.rs`, `config.rs` | Carpeta de datos (`countia.db`, `config.toml`, `copias/`, `logs/`, `tls/`) y configuración (puerto, https, abrir_navegador). |
| `logging.rs` | `tracing`, con el fichero activo `logs/countia.log` rotado a diario a `countia-AAAA-MM-DD.log` (se conservan 30). |
| `db/` | Una conexión SQLite en un `Mutex`; desde async se usa `Db::con(\|conn\| …)` (spawn_blocking). `migraciones.rs` usa `PRAGMA user_version` y carga los datos iniciales (categorías, reglas y perfil genérico). |
| `importar/` | `codificacion` (BOM/UTF-8/Windows-1252), `dinero` (texto → céntimos), `fecha`, `csv` (separador y cabecera automáticos, cargo/abono), `xml` (genérico + CAMT.053), `perfil` (perfiles de banco en JSON), `guardar` (inserción con deduplicación). `analizar()` prueba todos los perfiles activos y se queda con el que lee más movimientos. |
| `reglas.rs` | Motor de clasificación y CRUD de reglas; reaplicar, clasificar a mano y volver a automático. |
| `categorias.rs` | CRUD de categorías ("Sin clasificar" es `categoria_id IS NULL`, no una fila). |
| `movimientos.rs` | `Filtro` (fechas, categoría, texto/importe, ingreso/gasto) → SQL; listado paginado con totales. |
| `resumen.rs` | Totales por categoría, por mes y tabla cruzada; exportación CSV para Excel. |
| `copias.rs` | Copia diaria `VACUUM INTO` (`copias/countia-AAAA-MM-DD.db`, se conservan 30) y exportación. |
| `plataforma.rs` | Funciones del sistema operativo (arranque automático; en Windows irá el registro). |
| `web/` | Router axum. `seguridad.rs` valida `Host`/`:authority` (anti DNS rebinding) y exige la cabecera `X-CountIA` en peticiones que no sean GET (anti CSRF). `tls.rs` sirve HTTPS con un certificado autofirmado (rcgen + rustls/ring). `api/` contiene los endpoints JSON. `estaticos.rs` sirve `web/` y el favicon. |

Frontend (`web/`): JS vanilla sin build ni CDN. `app.js` es el núcleo (función `h()` para crear DOM, `api()`,
formato de euros/fechas, atajos de periodo, enrutado por hash). Cada pantalla está en `web/vistas/*.js` y se
registra con `CountIA.registrarVista`. `grafico.js` dibuja SVG a mano.

### Deduplicación

`huella = sha256(fecha | concepto normalizado | importe | saldo | n)` con índice `UNIQUE`, donde `n` cuenta los
movimientos idénticos anteriores **dentro del mismo fichero**. Así, reimportar, importar el mismo extracto en
otro formato o importar extractos solapados no duplica nada, y dos movimientos idénticos legítimos (sin saldo
que los distinga) se conservan.

## Convenciones

- **Dinero siempre en `i64` (céntimos). Nunca `f64`.** Los gastos son negativos. En el JS, `euros()` formatea
  céntimos sin pasar por coma flotante.
- Fechas en la BD como texto `AAAA-MM-DD`.
- Identificadores, mensajes y comentarios en español, salvo las APIs de terceros.
- Las migraciones publicadas no se modifican: se añade una nueva al final de `MIGRACIONES`.
- El código específico de Windows va detrás de `#[cfg(windows)]`; la app debe compilar y funcionar en Linux.
- La API devuelve los errores como `{"error": "mensaje"}`. Los errores de datos del usuario se crean con
  `web::error::validacion(...)` (código 400).
- El servidor escucha solo en `127.0.0.1`, nunca en `0.0.0.0`.
- TLS con `ring` (no `aws-lc-rs`), para compilar para Windows desde Linux sin cmake ni nasm.
- Los fixtures de `tests/fixtures/` son **ficticios** y conservan su codificación y finales de línea
  (`.gitattributes` con `-text`).
