# Plan: CountIA como aplicación de escritorio con Tauri 2

Rama: `dev`. Versión objetivo: **0.3.0**.

## Objetivo

Hoy CountIA es un servidor web local (axum en `127.0.0.1:8787`) que abre una pestaña del navegador,
con un icono en la bandeja para volver a abrirla. Eso le pide al usuario no técnico entender que
«la página» y «el programa» son cosas distintas: si cierra la pestaña, CountIA sigue en marcha; si
el puerto está ocupado, no arranca; si tiene varios navegadores, no sabe dónde se abrió.

Con Tauri 2, CountIA pasa a ser **una ventana propia** (WebView2 en Windows, WebKitGTK en Linux),
con su icono en la barra de tareas, su tamaño recordado y diálogos nativos para guardar ficheros.
El objetivo es mejorar la experiencia **sin reescribir** lo que ya funciona: la lógica, la API, los
tests, el actualizador firmado y el frontend vanilla se conservan.

Requisitos que se mantienen:

- Un único `.exe` portable para Windows 10, compilado desde Linux, instalado con `--install`.
- Sin Node ni paso de build en el frontend (JS vanilla, sin CDN).
- La aplicación compila y funciona en Linux (desarrollo).
- Dinero en céntimos `i64`, textos en español claro y letra grande.
- El actualizador propio (ed25519 + `ring`) sigue siendo el mecanismo de actualización.

## Decisiones de arquitectura

### 1. La ventana habla con el router axum en memoria, sin red (recomendado)

Tres opciones para conectar la ventana con el backend:

| Opción | Cómo | Valoración |
|---|---|---|
| A. Ventana apuntando a `http://127.0.0.1:8787` | `WebviewUrl::External` | La más rápida, pero conserva el puerto (ocupado, firewall, DNS rebinding, CSRF). Solo cambia el envoltorio. |
| **B. Protocolo propio → router axum** | `register_asynchronous_uri_scheme_protocol("countia", …)` pasa cada petición al `Router` con `tower::ServiceExt::oneshot` | **Recomendada.** Sin puerto ni TCP. Se reutiliza el router entero (estáticos + `/api`) y los mismos tests. El frontend no cambia: sigue haciendo `fetch('/api/...')`. |
| C. Reescribir la API como comandos Tauri (`invoke`) | `#[tauri::command]` por endpoint | Reescritura de ~30 endpoints y de `tests/api.rs`, y el frontend pasa a depender de `window.__TAURI__`. No compensa. |

Con la opción B, la ventana carga `countia://localhost/` (en Windows, Tauri lo expone como
`http://countia.localhost/`). Tauri 2 y axum 0.8 usan el mismo crate `http` 1.x, así que la
conversión `tauri::http::Request<Vec<u8>>` → `axum::body::Body` es directa.

```
 ┌──────────────── CountIA.exe ─────────────────────────────────────────┐
 │                                                                      │
 │  Ventana Tauri (WebView2)          Protocolo countia://              │
 │  web/index.html + app.js  ──fetch──▶  escritorio/protocolo.rs        │
 │                                        │  oneshot(request)           │
 │                                        ▼                             │
 │                               web::router_interno(estado)            │
 │                               (api/*, estaticos, sin filtro de red)  │
 │                                        │                             │
 │                                        ▼                             │
 │                          Db (SQLite) · importar · reglas · copias    │
 │                                                                      │
 │  single-instance · actualizar.rs  (cerrar la ventana cierra CountIA) │
 └──────────────────────────────────────────────────────────────────────┘
       Modo navegador (--navegador o sin WebView2): el mismo router por
       HTTP en 127.0.0.1, con seguridad.rs, exactamente como en 0.2.x.
```

El filtro de `seguridad.rs` (Host y `X-CountIA`) protege frente a webs abiertas en el navegador;
en el protocolo propio no hay red, así que el router interno va sin esa capa (pero con las cabeceras
CSP, que siguen siendo útiles).

### 2. Se conserva el modo navegador

`servir_http` y `tls.rs` se quedan como **modo navegador**, por tres motivos:

1. **Sin WebView2**: si la ventana no se puede crear (Windows 10 sin el runtime de WebView2),
   CountIA arranca en modo navegador y avisa con un `MessageBox` y un enlace para instalarlo.
   Nadie se queda sin programa tras actualizar.
2. **Transición desde 0.2.x** (ver fase 5): la pestaña abierta de la versión anterior necesita una
   respuesta por HTTP para no quedarse esperando.
3. **Desarrollo y capturas**: `scripts/generar-capturas.sh` usa Firefox contra el servidor HTTP.

Se elige en «Copias y ajustes» («Abrir CountIA en: su propia ventana / el navegador», se aplica al
reiniciar), con `modo = "navegador"` en `config.toml` o con `--navegador` en la línea de comandos.
El modo por defecto es `ventana`. El modo navegador funciona exactamente como 0.2.1, con su bandeja
(`bandeja.rs`) para «Salir».

### 3. Actualizador: se mantiene el propio

`tauri-plugin-updater` usa minisign, sus propios formatos de manifiesto y está pensado para
instaladores NSIS/MSI. El actualizador actual ya está publicado, probado y firmado, y las copias
instaladas solo aceptan la clave `CLAVE_PUBLICA`: **se mantiene**. Solo cambia lo que ve el usuario
durante la actualización (la ventana se cierra y se abre la nueva, en vez de recargar la pestaña).

### 4. Distribución: el `.exe` portable de siempre

Nada de instalador NSIS/MSI: se compila con `cargo build` (Tauri no exige `cargo tauri build`) y se
sigue usando `--install`.

**El destino de Windows pasa de `x86_64-pc-windows-gnu` a `x86_64-pc-windows-msvc`**, compilado desde
Linux con `cargo-xwin` (fase 0): con `gnu`, `webview2-com-sys` enlaza con `WebView2Loader.dll`, que
tendría que ir junto al `.exe` (sin ella el programa no llega ni a arrancar); con `msvc` el cargador
y el runtime de C (`static_vcruntime` de `tauri-build`) van dentro y sigue siendo **un único `.exe`**
que solo usa DLLs de Windows 10. La prueba de concepto ocupa 8,4 MB; CountIA 0.2.1, 11 MB.

### 5. Cierre de ventana, instancia única y bandeja (decidido el 2026-11-27)

- **Cerrar la ventana cierra CountIA** (apagado ordenado por el mismo canal `watch`). Es lo que
  espera quien no es técnico: la ventana *es* el programa. La copia diaria ya se hace al arrancar y
  cada hora mientras está abierto; la comprobación de actualizaciones, al arrancar y cada día.
- Si hay una importación o una actualización a medias, al cerrar se pregunta antes
  (evento `CloseRequested`).
- En modo ventana **no hay icono en la bandeja**: no hace falta. «Abrir la carpeta de datos» pasa a
  «Copias y ajustes». `bandeja.rs` se queda solo para el modo navegador.
- `tauri-plugin-single-instance`: abrir CountIA otra vez **trae la ventana al frente** (hoy abre
  otra pestaña). Se conserva el bloqueo de `countia.lock`, que protege la BD y lo usa
  `--tras-actualizar` para esperar a que se cierre la versión anterior.
- El arranque automático (`HKCU\…\Run`) sigue igual: al encender el ordenador **se abre la
  ventana** (hoy se abre el navegador). `orden_arranque` no cambia.

### 6. Sin IPC de Tauri desde JavaScript

Lo que el navegador no da en una ventana (guardar ficheros, abrir carpetas o enlaces) se resuelve
**en el backend**: el frontend llama a un endpoint normal y es Rust quien abre el diálogo nativo
(`tauri-plugin-dialog`) o el Explorador (`tauri-plugin-opener`). Así:

- el JS no depende de `window.__TAURI__` y funciona igual en los dos modos;
- las capacidades (`capabilities/*.json`) quedan vacías: la ventana no puede llamar a nada nativo;
- todo se puede probar con los tests de integración de siempre.

`/api/salud` añade `"modo": "ventana" | "navegador"` para que el frontend sepa qué botones mostrar.

## Fases

Una fase por commit, como hasta ahora. Cada fase termina con `cargo fmt`, `cargo clippy
--all-targets -- -D warnings`, `cargo test`, `node --check` del JS y, a partir de la fase 2, la
compilación para Windows.

### Fase 0 — Prueba de concepto (antes de tocar `src/`)

Un proyecto mínimo en el scratchpad para despejar los riesgos antes de comprometerse:

- [ ] Tauri 2 compila para `x86_64-pc-windows-gnu` desde Arch con mingw-w64 (`tauri-build` +
      recursos con windres). Si no, probar `x86_64-pc-windows-msvc` con `cargo-xwin`.
- [ ] Ventana con protocolo propio en Linux (`webkit2gtk-4.1`) y en un **Windows 10 real o máquina
      virtual**: `fetch` GET, POST con JSON y POST `multipart` (subida de un extracto) llegan con el
      cuerpo completo.
- [ ] Sin WebView2: qué error devuelve la creación de la ventana y que se puede capturar para pasar
      al modo navegador.
- [ ] Tamaño del `.exe` en release y que solo dependa de DLLs del sistema (el control de
      `build-windows.sh` con `objdump`).
- [ ] Wine: confirmar que `cargo test` sigue funcionando (los tests no abren ventanas). La ventana
      en wine no es fiable; las pruebas de interfaz serán en Windows real.

**Hecho cuando**: hay un «sí» o un «no, por esto» para cada punto, anotado al final de este plan.

### Fase 1 — Router interno y puente del protocolo

- `web::router_interno(estado)`: el router sin `seguridad::filtro` (sí con las cabeceras de
  seguridad). `web::router` sigue siendo el de HTTP.
- `src/escritorio/protocolo.rs`: convierte la petición de Tauri en una de axum, la pasa por el
  router con `oneshot` dentro del runtime de tokio y devuelve la respuesta. Sin Tauri en sus tipos
  públicos (funciones `http::Request` → `http::Response`) para poder probarlo sin ventana.
- Tests: los mismos casos de `tests/api.rs` (importar, listar, exportar CSV) por el puente.
- `api()` en `app.js` serializa el `FormData` a bytes antes de enviarlo
  (`new Response(fd)` → `arrayBuffer()` + su `Content-Type`). WebKitGTK se cuelga (segfault) si el
  cuerpo de una petición a un protocolo propio es un `FormData`, `File` o `Blob` (fase 0); como
  `ArrayBuffer` funciona hasta 24 MB y el backend (`Multipart` de axum) no cambia. En el navegador
  también funciona, así que no depende del modo.

**Hecho cuando**: `cargo test` prueba la API por los dos caminos y nada cambia para el usuario.

**Hecho (2026-11-27).** `tests/api.rs` ejecuta los 7 flujos por HTTP y por el puente (`http::…` y
`ventana::…`, con la dirección `countia://localhost/…` y sin `Host`), más las cabeceras de
seguridad, el límite de 25 MB y que la ventana no exige `Host` ni `X-CountIA`. `tests/js/` comprueba
con `node --test` que `api()` nunca envía un `FormData` ni un `Blob`. En el prototipo, la CSP de
CountIA (`'self'`) funciona en el protocolo propio de WebKitGTK y de WebView2 (Windows 10 real).

### Fase 2 — Ventana y ciclo de vida

- Dependencias: `tauri` (sin `tray-icon` ni `devtools` en release), `tauri-build`,
  `tauri-plugin-single-instance`, `tauri-plugin-dialog`, `tauri-plugin-opener`,
  `tauri-plugin-window-state`. Versiones exactas en `Cargo.toml`.
- `tauri.conf.json` (identificador `com.hexthecode.countia`, `withGlobalTauri: false`, sin
  `bundle`), `capabilities/` mínimo e icono desde `assets/countia.ico`.
- `build.rs`: `tauri-build` pasa a incrustar el icono, la versión y el manifiesto (conservando
  PerMonitorV2 y controles comunes v6) y enlaza estáticamente el runtime de C. Sigue mirando
  `CARGO_CFG_TARGET_OS`. Se quita `winresource`.
- Destino `x86_64-pc-windows-msvc` con `cargo xwin` en `.cargo/config.toml` (runner `wine`),
  `scripts/build-windows.sh`, `scripts/publicar.sh` y `CLAUDE.md`. El control de DLLs de
  `build-windows.sh` debe fallar si aparece `VCRUNTIME140.dll` o `WebView2Loader.dll`.
- `src/escritorio/mod.rs`: crea la app Tauri en el hilo principal (Windows y Linux), con el runtime
  de tokio del servidor; ventana de 1280×860, mínimo 1024×700, título «CountIA».
  `dragDropEnabled: false` para que funcione el arrastrar y soltar HTML de «Importar extracto».
- `app.rs`: elige modo (`ventana`/`navegador`), pasa al modo navegador si la ventana falla y añade
  `--navegador`. Cerrar la ventana envía `true` por el canal `watch` de apagado, como hoy «Salir».
- `bandeja.rs` se queda tal cual, solo para el modo navegador. `MessageBox` de
  `plataforma::mensaje` se queda para los errores antes de tener ventana.
- `config.rs`: campo `modo` (`ventana`/`navegador`), editable desde «Copias y ajustes».
  `abrir_navegador` solo se usa en modo navegador. Los `config.toml` existentes siguen leyéndose
  (`#[serde(default)]`).

**Hecho cuando**: en Linux `cargo run` abre la ventana con todas las pantallas funcionando, cerrarla
cierra CountIA de forma ordenada, abrir otra vez trae la ventana al frente y `--navegador` funciona
como 0.2.1.

**Hecho (2026-11-27).** En Linux: la ventana carga todas las pantallas por el protocolo propio,
abrir CountIA otra vez trae la ventana al frente (la segunda instancia termina en 0,1 s), Ctrl+C
la cierra de forma ordenada, `--navegador` funciona como 0.2.1 y, sin pantalla gráfica, pasa solo
al modo navegador. Para Windows (`cargo xwin`, `msvc`): compila sin avisos, clippy limpio, los
tests pasan en wine y, en wine (sin WebView2), el `.exe` avisa y sigue en modo navegador. El `.exe`
de release ocupa 19 MB (11 MB la 0.2.1) y solo usa DLLs de Windows 10. Cambios respecto a lo
previsto:

- `tauri-plugin-dialog` ya se usa: al cerrar con una actualización instalándose (aviso, no se
  cierra) o con una vista previa de importación sin guardar (pregunta «Cerrar sin importar» /
  «Volver a CountIA»). Para que esto último no pregunte en balde, «Cancelar» en la vista previa
  la descarta en el servidor (`DELETE /api/importar/pendiente/{token}`).
- `tauri-plugin-opener` y `tauri-plugin-window-state` se añaden cuando se usen (fases 3 y 4).
- `tray-icon` baja a la 0.25, la misma que usa Tauri: dos versiones enlazan dos `gtk-sys` y Cargo
  no lo permite (aunque la bandeja solo exista en Windows).
- El icono del `.exe` pasa al recurso 32512 (el que pone `tauri-build`); la bandeja lo carga de ahí.
- `/api/salud` devuelve ya `"modo"` y `PUT /api/ajustes` acepta `modo` (la casilla, en la fase 3).
- `build-windows.sh` pasa a `cargo xwin` en esta fase (con `gnu` ya no se puede compilar) y falla
  si el `.exe` depende del runtime de C o de `WebView2Loader.dll`. `generar-capturas.sh` usa
  `modo = "navegador"`.
- La ventana se maximiza si no cabe en la pantalla (portátiles de 1366×768).

Pendiente de probar en Windows 10 real (con `dist/prueba-fase2/`): la ventana, cerrarla con la X
(también con una vista previa a medias), volver a abrir CountIA con la ventana abierta y minimizada,
`--navegador` con su bandeja, y el arranque automático con `--install`.

### Fase 3 — Adaptar el frontend a la ventana

Lo que en una ventana no funciona igual que en el navegador:

| Hoy | En la ventana |
|---|---|
| `<a download href="/api/movimientos/exportar.csv?…">` | Botón que llama a `POST /api/escritorio/guardar-csv` → diálogo nativo «Guardar como…» con nombre sugerido (`movimientos-2026-11.csv`) y aviso «Guardado en …» con botón «Abrir carpeta». |
| `<a download href="/api/copias/exportar">` | Igual, con `POST /api/escritorio/guardar-copia`. |
| Menú de la bandeja | «Abrir la carpeta de datos» y «Abrir la carpeta de copias» en «Copias y ajustes». |
| `config.toml` a mano | «Abrir CountIA en: su propia ventana / el navegador» en «Copias y ajustes» (`PUT /api/ajustes`, se aplica al reiniciar). |
| Enlaces externos (novedades en GitHub) | `POST /api/escritorio/abrir-enlace` solo para URLs de una lista permitida, que abre el navegador del sistema. |
| Actualización: «esta página se recargará sola» | «CountIA se cerrará y se volverá a abrir solo en unos segundos». El sondeo de `/api/salud` solo en modo navegador. |
| `confirm()` / `alert()` | Funcionan en WebView2, pero se sustituyen por un diálogo propio (`CountIA.preguntar`) con botones grandes y textos claros («Sí, instalar» / «No, ahora no»). |

Los endpoints de `/api/escritorio/*` solo existen en modo ventana (en modo navegador devuelven 404
y el JS usa los enlaces de siempre).

**Hecho cuando**: todas las acciones de las cinco pantallas funcionan en los dos modos.

### Fase 4 — Mejoras de UI/UX propias de una app de escritorio

Ahora que hay ventana propia, mejoras pensadas para quien no es técnico (se puede recortar):

- **Navegación lateral** con icono y texto grandes en lugar de la barra superior: aprovecha mejor
  las pantallas anchas y deja sitio a «Inicio». Se pliega a solo iconos por debajo de 1100 px.
- **Pantalla «Inicio»**: resultado del mes en curso frente al anterior, última importación
  («hace 12 días: importa el extracto de noviembre»), movimientos sin clasificar con un botón para
  revisarlos y estado de la última copia. Es la pantalla al abrir.
- **Tamaño de letra** en «Copias y ajustes» (Normal / Grande / Muy grande) con el zoom del webview,
  más Ctrl + / Ctrl − / Ctrl 0. Se guarda en `config.toml`.
- **Importar arrastrando** el extracto sobre cualquier parte de la ventana, no solo en la zona de
  «Importar extracto».
- **Atajos de teclado** visibles en los menús: Ctrl+I importar, Ctrl+F buscar en movimientos,
  Ctrl+E exportar.
- **Ventana recordada** (tamaño, posición, maximizada) con `tauri-plugin-window-state`.
- **Barra de estado** discreta al pie: versión, «Copia de hoy hecha» y aviso de actualización (que
  sustituye a la banda superior).
- Revisión de estados vacíos y mensajes de error en las cinco pantallas, contraste AA en claro y
  oscuro (el tema oscuro ya existe en `app.css`), foco visible y navegación con teclado.

**Hecho cuando**: las pantallas nuevas se ven bien a 1024×700 y a 1920×1080, en claro y oscuro, y
las capturas del README están regeneradas.

### Fase 5 — Windows, transición desde 0.2.x y publicación

- `scripts/build-windows.sh` y `scripts/publicar.sh` con Tauri y `msvc` (mismo zip y mismo
  `ultima.json`).
- **Paso de 0.2.x a 0.3.0** con el actualizador: la versión 0.2.x descarga el `.exe` nuevo, lo
  sustituye y lo arranca con `--tras-actualizar`, mientras su pestaña del navegador sondea
  `/api/salud` por HTTP. Para que esa pestaña no se quede colgada, tras `--tras-actualizar` la
  versión nueva:
  1. abre su ventana (aunque `tras_actualizar` hoy evita abrir una pestaña nueva);
  2. sirve **HTTP durante 5 minutos** en el puerto de siempre, con una página que dice «CountIA ya
     se abre en su propia ventana. Puedes cerrar esta pestaña»; después cierra el puerto.
- Prueba completa en **Windows 10 real** (también lo pendiente de la bandeja del modo navegador, que
  no se pudo probar en wine): instalar, arranque automático, ventana, cerrar, importar, exportar,
  actualizar de 0.2.1 a 0.3.0 con un servidor local (`COUNTIA_URL_ACTUALIZACIONES`), cambiar de modo
  desde los ajustes y modo navegador sin WebView2.
- `assets/LEEME.txt`, README, `CLAUDE.md` (módulo `escritorio/`, modos, comandos) y apartado 0.3.0
  en `CHANGELOG.md`.

**Hecho cuando**: 0.3.0 publicada y una instalación 0.2.1 real se actualiza sola a la ventana.

## Archivos afectados (resumen)

| Archivo | Cambio |
|---|---|
| `Cargo.toml` | Tauri y plugins; fuera `winresource`. |
| `build.rs` | `tauri-build` con el manifiesto actual. |
| `tauri.conf.json`, `capabilities/default.json` | Nuevos. |
| `src/escritorio/{mod,protocolo}.rs` | Nuevos: app Tauri y puente del protocolo. |
| `src/app.rs` | Modos, `--navegador`, fallback, transición. |
| `src/bandeja.rs` | Sin cambios (solo modo navegador). |
| `src/web/mod.rs`, `src/web/api/mod.rs` | `router_interno`; endpoints `/api/escritorio/*`; `modo` en `/api/salud`. |
| `src/config.rs`, `src/web/api/ajustes.rs` | Campos `modo` y tamaño de letra. |
| `web/app.js`, `web/app.css`, `web/index.html` | Navegación lateral, diálogo propio, barra de estado, zoom. |
| `web/vistas/*.js` | Exportar/guardar, Inicio (`inicio.js`, nuevo), arrastrar y soltar. |
| `scripts/*.sh`, `assets/LEEME.txt`, `README.md`, `CLAUDE.md`, `CHANGELOG.md` | Documentación y build. |

## Riesgos

| Riesgo | Mitigación |
|---|---|
| ~~Tauri no compila bien para `windows-gnu` desde Linux.~~ | Resuelto en la fase 0: destino `msvc` con `cargo-xwin`. |
| Windows 10 sin runtime de WebView2. | Fallback automático al modo navegador con aviso y enlace de descarga. |
| WebView2 no funciona en wine: menos pruebas automáticas de la interfaz. | Tests de API por el puente (fase 1); pruebas de interfaz en Windows real o máquina virtual. Los tests de CountIA sí pasan en wine con `msvc`. |
| ~~Cuerpos `multipart` grandes por el protocolo propio.~~ | Resuelto en la fase 0: hasta 24 MB enviando bytes; `FormData` directo cuelga WebKitGTK. |
| Los cuelgues de WebKitGTK con cuerpos `Blob` reaparecen en otro sitio. | Todas las peticiones pasan por `api()`; `tests/js/api.test.mjs` comprueba que nunca se envía un `FormData`/`Blob`. |
| La pestaña de 0.2.x se queda esperando tras actualizar. | HTTP temporal tras `--tras-actualizar` (fase 5). |
| El antivirus desconfía de un `.exe` nuevo que crea un webview. | Mismo nombre, ruta e icono; se prueba en Windows Defender en la fase 5. |

## Fuera de alcance

- Instaladores NSIS/MSI, firma de código Authenticode y tienda de Microsoft.
- macOS, Android e iOS (Tauri los permite, pero no hay usuarios ahí).
- Pasar el frontend a un framework (React, Svelte…) o añadir un paso de build.
- Cambiar el actualizador a `tauri-plugin-updater`.

## Decisiones del usuario (2026-11-27)

1. **Cerrar la ventana cierra CountIA** del todo.
2. **Al encender Windows se abre la ventana.**
3. **Fase 4**: todas las mejoras, tal como están descritas.
4. **El modo navegador se ofrece** en «Copias y ajustes».

## Resultados de la fase 0 (2026-11-27)

Prueba de concepto en `prototipos/fase0-tauri/`: Tauri 2.x (wry 0.57, `tauri-runtime-wry` 2.12),
ventana con el protocolo `countia` servido por un router axum 0.8 en memoria, y una página que se
prueba sola y escribe `resultado-spike.txt` junto al ejecutable.

| Comprobación | Resultado |
|---|---|
| Compila para Linux (webkit2gtk-4.1 2.54) | **Sí.** |
| GET, POST JSON con tildes, error 400 `{"error"}`, cabeceras `Content-Disposition` por el protocolo propio (Linux) | **Sí.** |
| Subida de ficheros (Linux) | **Sí como bytes** (`ArrayBuffer`, multipart en `Uint8Array` o `FormData` serializado con `new Response(fd)`): 10 KB, 5 MB y 24 MB, 0,4-0,6 s. **No con `FormData`, `File` o `Blob` como cuerpo: segfault dentro de WebKitGTK** (`webkit_uri_scheme_request_get_http_body`). Ver fase 1. |
| `window.__TAURI_INTERNALS__` en una página del protocolo propio | Existe (Tauri lo inyecta siempre); sin capacidades asignadas no puede llamar a nada. |
| Compila para `x86_64-pc-windows-gnu` | Sí, pero **depende de `WebView2Loader.dll`** y sin ella no arranca (ni mensaje). **Descartado.** |
| Compila para `x86_64-pc-windows-msvc` con `cargo-xwin` 0.24 | **Sí: un único `.exe` de 8,4 MB**, solo con DLLs de Windows 10 (ni `WebView2Loader.dll` ni `VCRUNTIME140.dll`). |
| CountIA 0.2.1 actual con `msvc` | Compila (12 MB) y **los 70 tests pasan en wine**. Sin `tauri-build` depende de `VCRUNTIME140.dll`: se resuelve en la fase 2. |
| Sin runtime de WebView2 (wine) | Crear la ventana devuelve `Err("Could not find the webview runtime, make sure it is installed")`: **se puede capturar** y pasar al modo navegador. |
| Ventana con WebView2 en **Windows 10 real** | **Sí** (2026-11-27, WebView2 158): los 21 casos bien, incluidas la CSP de CountIA y las subidas como `Blob` y `FormData` (ver abajo). |

Requisitos nuevos en Linux: `rustup target add x86_64-pc-windows-msvc`, `cargo install --locked
cargo-xwin`, `clang`, `lld` y `llvm` (ya instalados), y `XWIN_ACCEPT_LICENSE=1` (el usuario aceptó la
licencia de Microsoft del CRT y el SDK el 2026-11-27; se descargan en `~/.cache/cargo-xwin`).

### Prueba en Windows 10 real (2026-11-27)

`dist/prueba-tauri/CountIA-prueba-tauri.exe` en un Windows 10 real con WebView2 158
(`Edg/158.0.0.0`): **0 fallos en los 21 casos.**

| Caso | Resultado |
|---|---|
| Origen de la página | `http://countia.localhost/?caso=todos`, como se esperaba. |
| GET JSON, POST JSON con tildes, error 400 `{"error"}`, `Content-Disposition` del CSV | Bien. |
| Subida como `ArrayBuffer`, multipart manual y `FormData` serializado (`new Response(fd)`) | Bien con 10 KB, 5 MB y 24 MB (24 MB en ~0,6 s). |
| Subida como `Blob` y `FormData` directos | **También bien** (en WebKitGTK hacen segfault). La serialización de `api()` sigue haciendo falta para Linux y no cuesta nada en Windows. |
| CSP de CountIA (`'self'`) | La página, su script y los `fetch` al mismo origen funcionan con la CSP puesta. |
| `__TAURI_INTERNALS__` | Existe, como en Linux; sin capacidades no puede llamar a nada. |

**Decisión**: la condición de la fase 2 se cumple; se puede empezar.
