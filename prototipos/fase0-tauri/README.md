# Prototipo de la fase 0 (Tauri 2)

Prueba de concepto del plan `docs/plan-tauri.md`, no forma parte de CountIA. Una ventana Tauri 2
carga `countia://localhost/` (en Windows, `http://countia.localhost/`), y un router axum en memoria
atiende esas peticiones, sin TCP. La página `src/prueba.js` se prueba sola: GET, POST JSON, errores,
cabeceras de descarga y subidas de 10 KB, 5 MB y 24 MB de varias formas. Escribe cada paso en
`resultado-spike.txt`, junto al ejecutable.

```bash
cd prototipos/fase0-tauri
cargo run -- --caso=formdata-response --salir        # Linux; casos: arraybuffer, multipart-manual,
                                                     # formdata-response, blob, formdata, todos
XWIN_ACCEPT_LICENSE=1 cargo xwin build --release --target x86_64-pc-windows-msvc   # Windows
```

Sin `--salir`, la ventana se queda abierta al terminar. En Linux, los casos `blob` y `formdata`
provocan un segfault dentro de WebKitGTK (ver los resultados en el plan).
