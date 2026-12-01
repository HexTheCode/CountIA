# CountIA

Pequeña herramienta de contabilidad local para autónomos y pymes (nació para una autoescuela).
Importa extractos bancarios (Excel/CSV/XML), clasifica los movimientos por reglas y los muestra en una web
local. Es un único `.exe` en Rust para Windows 10 (se desarrolla en Linux). El usuario final no es
técnico: la interfaz y los mensajes van en español claro y con letra grande.

## Comandos

```bash
cargo build                                   # compilar
cargo test                                    # tests unitarios + integración (tests/)
cargo clippy --all-targets -- -D warnings     # debe quedar limpio
cargo fmt                                     # formatear antes de cada commit
COUNTIA_DATA_DIR=dev-data cargo run           # arrancar con datos de desarrollo (dev-data/ está en .gitignore)
python3 scripts/generar-icono.py              # regenerar el icono provisional (requiere Pillow)
python3 scripts/generar-fixtures-excel.py /tmp/fx   # hojas de cálculo ficticias de tests/fixtures (ver el script)
python3 scripts/generar-fixtures-plantillas.py /tmp/fx   # plantilla_factura.xlsx/.odt ficticias (openpyxl + soffice)
scripts/generar-capturas.sh                   # capturas del README (docs/capturas/) con datos ficticios; firefox + node 22+ + Pillow
for f in web/app.js web/grafico.js web/vistas/*.js; do node --check "$f"; done   # sintaxis del JS

# Windows (compilación cruzada con mingw-w64; .cargo/config.toml pone el linker y wine como runner)
cargo build --target x86_64-pc-windows-gnu
cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings
WINEPREFIX=/tmp/countia-wine cargo test --target x86_64-pc-windows-gnu   # tests en wine
scripts/build-windows.sh                      # release → dist/CountIA-<versión>.zip (CountIA.exe + LEEME.txt)
scripts/publicar.sh --prueba                  # build + firma + verificación en dist/, sin publicar
scripts/publicar.sh                           # además etiqueta vX.Y.Z y crea la Release en GitHub
```

Requisitos para Windows (Arch): `rustup` (sustituye al paquete `rust`) con `rustup target add
x86_64-pc-windows-gnu`, `mingw-w64-gcc`, `wine` y `zip`. Conviene un `WINEPREFIX` aparte: en wine el
escritorio del prefijo enlaza con el `~/Desktop` real, y la instalación deja ahí `CountIA.lnk`.

Variables de entorno:
- `COUNTIA_DATA_DIR`: carpeta de datos alternativa (por defecto `%APPDATA%\CountIA` o `~/.local/share/CountIA`).
- `COUNTIA_LOG`: filtro de `tracing` (por defecto `info`; p. ej. `COUNTIA_LOG=debug`).
- `COUNTIA_URL_ACTUALIZACIONES`: base de las Releases (por defecto la de GitHub). Para probar una
  actualización completa en wine con `python3 -m http.server` sirviendo `latest/download/ultima.json`
  y `download/vX.Y.Z/CountIA.exe`; la firma se comprueba igual.

En modo debug, `rust-embed` lee `web/` del disco: los cambios del frontend se ven al recargar sin recompilar.
En release, el frontend va embebido en el binario.

## Arquitectura

Biblioteca (`src/lib.rs`) más un binario fino (`src/main.rs`), para que `tests/` pueda usar todo.

| Módulo | Qué hace |
|---|---|
| `app.rs` | Línea de comandos (`--install`, `--uninstall`), instancia única (bloqueo de `countia.lock`), copia diaria antes de abrir la BD, runtime de tokio, HTTP/HTTPS y apagado ordenado (canal `watch`; Ctrl+C en Linux, «Salir» de la bandeja en Windows). El puerto se abre antes de mostrar la bandeja para avisar si está ocupado. |
| `paths.rs`, `config.rs` | Carpeta de datos (`countia.db`, `config.toml`, `copias/`, `logs/`, `tls/`) y configuración (puerto, https, abrir_navegador). |
| `logging.rs` | `tracing`, con el fichero activo `logs/countia.log` rotado a diario a `countia-AAAA-MM-DD.log` (se conservan 30). |
| `db/` | Una conexión SQLite en un `Mutex`; desde async se usa `Db::con(\|conn\| …)` (spawn_blocking). `migraciones.rs` usa `PRAGMA user_version` y carga los datos iniciales (categorías, reglas, perfil genérico; la v2 añade el formato `excel`, el perfil de Kutxabank y reglas para sus abreviaturas; la v3, las tablas de facturas y la plantilla «Básica»). |
| `importar/` | `codificacion` (BOM/UTF-8/Windows-1252), `dinero` (texto → céntimos), `fecha`, `csv` (separador y cabecera automáticos, cargo/abono; `analizar_filas` analiza cualquier tabla de textos), `excel` (`.xls`/`.xlsx`/`.ods` con calamine, detectado por la firma del fichero: cada hoja se pasa a textos y va por `csv::analizar_filas`; los números de Excel se convierten a texto con 2 decimales en la frontera), `xml` (genérico + CAMT.053), `perfil` (perfiles de banco en JSON), `guardar` (inserción con deduplicación). `analizar()` prueba todos los perfiles activos y se queda con el que lee más movimientos; en empate gana el primero, y `perfil::cargar` pone los de un banco concreto antes que los automáticos. |
| `reglas.rs` | Motor de clasificación y CRUD de reglas; reaplicar, clasificar a mano y volver a automático. |
| `categorias.rs` | CRUD de categorías ("Sin clasificar" es `categoria_id IS NULL`, no una fila). |
| `movimientos.rs` | `Filtro` (fechas, categoría, texto/importe, ingreso/gasto) → SQL; listado paginado con totales. |
| `resumen.rs` | Totales por categoría, por mes y tabla cruzada; exportación CSV para Excel. |
| `facturas/` | Facturas emitidas. `motor.rs`: plantillas HTML tipo Mustache (`{{x}}` escapado, saltos de línea a `<br>`; `{{#lista}}…{{/lista}}` repite o muestra si no está vacío; `{{^x}}…{{/x}}` si está vacío; los campos de cada elemento llevan prefijo, `{{linea.concepto}}`, `{{iva.cuota}}`). `plantillas.rs`: CRUD de plantillas, `MARCADORES` (lista oficial con su explicación) y `revisar()` (sintaxis + avisos de marcadores desconocidos). `mod.rs`: emisor (fila única en JSON, se copia en cada factura al guardarla), facturas y líneas, numeración `serie+año-NNNN` correlativa por serie y año, `calcular()` (cantidades en centésimas, IVA por tipo sobre la suma de bases, IRPF sobre la base, redondeo con enteros) y `html()`. |
| `generar_plantillas/` | Convierte un documento en plantilla HTML (sin guardarla): `excel.rs` (`.xlsx`/`.xls`/`.ods` con calamine: celdas combinadas y, en `.xlsx`, formato de celda) y `odt.rs` (árbol de `content.xml` + estilos de `styles.xml`, cabecera/pie, tablas, listas, imágenes como `data:`). Envuelve en `{{#lineas}}`/`{{#desglose_iva}}` las filas que usan `{{linea.…}}`/`{{iva.…}}` (salvo que el documento ya traiga bloques) y repara marcadores partidos por etiquetas. Detecta el formato por el contenido. |
| `copias.rs` | Copia diaria `VACUUM INTO` (`copias/countia-AAAA-MM-DD.db`, se conservan 30) y exportación. |
| `actualizar.rs` | Actualización automática desde GitHub Releases: `ultima.json` (versión, sha256, firma, notas), firma ed25519 sobre `mensaje_firmado(versión, sha256)` verificada con `ring` y la clave `CLAVE_PUBLICA`; la URL del `.exe` se construye a partir de la versión. `sustituir_exe` renombra el `.exe` en marcha a `.viejo` y pone el nuevo; `relanzar` arranca el nuevo con `--tras-actualizar` (espera al bloqueo, no abre otra pestaña y borra `.viejo`). Una firma no válida deja esa versión como rechazada. HTTP con `ureq` (rustls + ring). |
| `plataforma/` | Funciones del sistema operativo. `mod.rs` es la parte portable (rutas, comparación de rutas) y `windows.rs` instala (copia el `.exe` a `%LOCALAPPDATA%\Programs\CountIA`, accesos directos en el menú Inicio y el escritorio con `mslnk`), activa el arranque automático (`HKCU\…\Run`, con `winreg`) y muestra avisos con `MessageBox`. Fuera de Windows no hay instalación y los avisos van a la consola. |
| `bandeja.rs` | Solo Windows. Icono de la bandeja (`tray-icon`) en el hilo principal con su bucle de mensajes; el servidor corre en otro hilo. Menú: abrir, carpeta de datos, salir (apagado ordenado). |
| `web/` | Router axum. `api/actualizacion.rs`: estado, comprobación (diaria en segundo plano y manual) e instalación; el apagado tras instalar usa `Estado::apagado`. `seguridad.rs` valida `Host`/`:authority` (anti DNS rebinding) y exige la cabecera `X-CountIA` en peticiones que no sean GET (anti CSRF). `tls.rs` sirve HTTPS con un certificado autofirmado (rcgen + rustls/ring). `api/` contiene los endpoints JSON; `api/facturas.rs` sirve también el HTML de cada factura (`/api/facturas/{id}/html`, con `?imprimir=1` añade `/imprimir.js`). `estaticos.rs` sirve `web/` y el favicon. |

`build.rs` incrusta en el `.exe` de Windows el icono (`assets/countia.ico`, id 1, que también usa la bandeja),
la información de versión y el manifiesto (Windows 10, DPI, controles comunes v6). Mira el SO de destino
(`CARGO_CFG_TARGET_OS`), no `cfg(windows)`. En release, el `.exe` usa `windows_subsystem = "windows"` (sin
consola): los errores de `main` se muestran con `plataforma::mensaje` y quedan en el log. `assets/LEEME.txt`
es el manual del usuario final; `build-windows.sh` lo convierte a UTF-8 con BOM y CRLF.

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
- Las plantillas de factura nunca reciben HTML sin escapar desde los datos. Su JavaScript no se
  ejecuta (CSP `script-src 'self'`; la vista previa va en un `<iframe sandbox srcdoc>`).
- Identificadores, mensajes y comentarios en español, salvo las APIs de terceros.
- Las migraciones publicadas no se modifican: se añade una nueva al final de `MIGRACIONES`.
- El código específico de Windows va detrás de `#[cfg(windows)]`; la app debe compilar y funcionar en Linux.
- La API devuelve los errores como `{"error": "mensaje"}`. Los errores de datos del usuario se crean con
  `web::error::validacion(...)` (código 400).
- El servidor escucha solo en `127.0.0.1`, nunca en `0.0.0.0`.
- TLS con `ring` (no `aws-lc-rs`), para compilar para Windows desde Linux sin cmake ni nasm.
- Publicar versiones: subir `version` en `Cargo.toml`, apartado en `CHANGELOG.md` (texto para el usuario
  final) y `scripts/publicar.sh`. La clave privada (`~/.config/countia/clave-actualizaciones.pem`) no
  entra nunca en el repositorio; si cambia, hay que cambiar `CLAVE_PUBLICA` y las copias ya instaladas
  dejarán de aceptar actualizaciones.
- Los fixtures de `tests/fixtures/` son **ficticios** y conservan su codificación y finales de línea
  (`.gitattributes` con `-text`).
