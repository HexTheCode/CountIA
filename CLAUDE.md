# CountIA

Contabilidad local para una autoescuela. Importa extractos bancarios (CSV/XML), clasifica los
movimientos por reglas y los muestra en una web local. Es un único `.exe` en Rust para Windows 10
(se desarrolla en Linux). El usuario final no es técnico: la interfaz y los mensajes van en español
claro.

## Comandos

```bash
cargo build                                   # compilar
cargo test                                    # tests unitarios + integración
cargo clippy --all-targets -- -D warnings     # debe quedar limpio
cargo fmt                                     # formatear antes de cada commit
COUNTIA_DATA_DIR=dev-data cargo run           # arrancar con datos de desarrollo (dev-data/ está en .gitignore)
```

Variables de entorno:
- `COUNTIA_DATA_DIR`: carpeta de datos alternativa (por defecto `%APPDATA%\CountIA` o `~/.local/share/CountIA`).
- `COUNTIA_LOG`: filtro de `tracing` (por defecto `info`, p. ej. `COUNTIA_LOG=debug`).

## Arquitectura

- `src/main.rs`: binario fino que llama a `app::ejecutar`. Todo lo demás está en la biblioteca (`src/lib.rs`)
  para que `tests/` pueda usarla.
- `src/app.rs`: línea de comandos (`--install`, `--uninstall`), instancia única (bloqueo sobre `countia.lock`),
  runtime de tokio y apagado ordenado (canal `watch`).
- `src/paths.rs`: rutas de la carpeta de datos (`countia.db`, `config.toml`, `copias/`, `logs/`, `tls/`).
- `src/config.rs`: `config.toml` (puerto, https, abrir_navegador).
- `src/logging.rs`: `tracing`, con el fichero activo `logs/countia.log` rotado a diario a `countia-AAAA-MM-DD.log`.
- `src/db/`: una conexión SQLite en `Mutex`; desde async se usa `Db::con(|conn| …)` (spawn_blocking).
  `migraciones.rs` aplica migraciones con `PRAGMA user_version`.
- `src/web/`: router axum. `seguridad.rs` valida la cabecera `Host` (anti DNS rebinding) y exige la cabecera
  `X-CountIA` en peticiones que no sean GET (anti CSRF). `estaticos.rs` sirve `web/` embebido con `rust-embed`.
  `api/` contiene los endpoints JSON.
- `web/`: frontend vanilla (HTML/CSS/JS), sin npm ni CDN. Todas las peticiones de escritura llevan la cabecera `X-CountIA: 1`.

## Convenciones

- **Dinero siempre en `i64` (céntimos). Nunca `f64`.** Los gastos son negativos.
- Fechas en la BD como texto `AAAA-MM-DD`.
- Identificadores, mensajes y comentarios en español, salvo en las APIs de terceros.
- Las migraciones publicadas no se modifican: se añade una nueva al final de `MIGRACIONES`.
- El código específico de Windows va detrás de `#[cfg(windows)]`; la app debe compilar y funcionar en Linux.
- La API devuelve los errores como `{"error": "mensaje"}`. Los errores de datos del usuario se crean con
  `web::error::validacion(...)` (código 400).
- El servidor escucha solo en `127.0.0.1`, nunca en `0.0.0.0`.
