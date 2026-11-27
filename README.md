<p align="center">
  <img src="assets/countia.png" alt="Icono de CountIA" width="96">
</p>

# CountIA

**Pequeña herramienta de contabilidad que funciona en local, pensada para autónomos y pymes.**

Importas los extractos de tu banco, CountIA clasifica cada movimiento en categorías según unas reglas
sencillas y te enseña cuánto entra y sale cada mes y en qué. Todo se queda en tu ordenador: no hay
cuentas, ni nube, ni suscripciones.

Es un único programa (`CountIA.exe`) que se abre en el navegador. No hace falta instalar nada más ni
saber de informática: la interfaz está en español, con letra grande y mensajes claros.

![Resumen de CountIA: ingresos, gastos y resultado del año, gráfico por meses y reparto por categorías](docs/capturas/resumen.png)

<sub>Capturas hechas con datos ficticios.</sub>

## Cómo funciona

```mermaid
flowchart LR
    banco["🏦 Web del banco"] -->|descargas el extracto<br/>Excel, CSV o XML| importar["📄 Importar<br/>vista previa y<br/>sin duplicados"]
    importar --> reglas["🏷️ Reglas<br/>«BIZUM» → Bizum<br/>«MODELO 791» → Tasas DGT"]
    reglas --> bd[("💾 Base de datos<br/>en tu ordenador")]
    bd --> mov["📋 Movimientos<br/>filtrar, buscar y<br/>cambiar a mano"]
    bd --> res["📊 Resumen<br/>por mes y categoría"]
    res -->|exportar| excel["📗 Excel / gestoría"]
    bd -.->|cada día| copias["🗂️ Copias de seguridad"]
```

## Qué hace

- **Importa extractos bancarios** en Excel (`.xls`, `.xlsx`), OpenDocument (`.ods`), CSV o XML
  (incluido el estándar CAMT.053). Detecta solo el separador, la codificación, el formato de fechas
  e importes y las columnas, y trae un perfil listo para el Excel de **Kutxabank**. Antes de
  guardar enseña una vista previa y, si hay filas que no se pueden leer, dice cuáles y por qué.
- **No duplica movimientos**: puedes importar el mismo extracto dos veces, o extractos que se solapan,
  sin miedo.
- **Clasifica automáticamente** con reglas del tipo «si el concepto contiene *BIZUM*, va a la
  categoría *Bizum*». Las reglas y las categorías se crean y editan desde la propia web, y cualquier
  movimiento se puede cambiar a mano.
- **Resumen** por categoría y por mes, con gráficos, y **exportación a Excel** (CSV).
- **Copias de seguridad automáticas** cada día (se guardan las últimas 30) y exportación de una copia
  con un clic.
- **En Windows**: icono junto al reloj, arranque automático al encender el ordenador, instalación sin
  permisos de administrador y **actualización con un clic** (las versiones van firmadas y CountIA
  comprueba la firma antes de instalarlas).

### Lo que no es

CountIA no es un programa de facturación ni de contabilidad oficial: no hace facturas, ni asientos, ni
presenta impuestos. Sirve para tener ordenados los movimientos del banco y saber de un vistazo cómo va
el negocio. Para lo oficial, sigue con tu gestoría; CountIA te ayuda a llevarle las cuentas claras.

## Privacidad

- Los datos se guardan en una base de datos SQLite en tu ordenador
  (`%APPDATA%\CountIA` en Windows, `~/.local/share/CountIA` en Linux).
- La web solo escucha en `127.0.0.1`: no se puede abrir desde otro ordenador de la red ni desde
  internet.
- CountIA no envía tus datos a ningún sitio. Lo único que hace por internet es descargar, una vez
  al día, un pequeño fichero de este repositorio para saber si hay una versión nueva. Se puede
  desactivar en «Copias y ajustes».

## Instalación (Windows 10 y 11)

1. Descarga el último `CountIA-<versión>.zip` de la página de
   [Releases](https://github.com/HexTheCode/CountIA/releases) y descomprímelo.
2. Haz doble clic en `CountIA.exe`. La primera vez, Windows puede mostrar el aviso
   «Windows protegió su PC», porque el programa no está firmado: pulsa «Más información» y
   «Ejecutar de todas formas».
3. Se abre el navegador con CountIA. Para que arranque solo al encender el ordenador, ve a
   «Copias y ajustes» y marca la casilla de arranque automático.

El fichero `LEEME.txt` del zip explica el uso diario, cómo actualizar, cómo desinstalar y qué hacer si
algo falla.

## Primeros pasos

1. **Importar extracto**: descarga el extracto desde la web de tu banco (Excel, CSV o XML) y arrástralo a la
   página.
2. **Reglas y categorías**: CountIA trae unas categorías y reglas de ejemplo (Bizum, transferencias,
   recibos, comisiones, TPV, tasas…). Cámbialas, bórralas o añade las tuyas según tu negocio.
   Pulsa «Reaplicar reglas» para volver a clasificar lo ya importado.
3. **Movimientos** y **Resumen**: filtra por fechas o categoría, busca por concepto o importe y
   exporta lo que necesites a Excel.

| Movimientos | Reglas y categorías |
|---|---|
| ![Lista de movimientos con filtros por fecha, categoría y texto, y totales del periodo](docs/capturas/movimientos.png) | ![Reglas de clasificación: «si el concepto contiene…, va a la categoría…», con prioridad](docs/capturas/reglas.png) |

Si el extracto de tu banco no se lee bien, en «Copias y ajustes → Perfiles de banco» se puede
describir su formato (separador, columnas, formato de fecha…) sin tocar el programa.

## Desarrollo

CountIA está escrito en **Rust** (axum, SQLite con rusqlite, ventana con Tauri 2) con un frontend en
**JavaScript sin dependencias** (sin build ni CDN). Se desarrolla en Linux y se compila para Windows
desde Linux.

```bash
cargo build                                    # compilar (en Linux necesita webkit2gtk-4.1)
cargo test                                     # tests
cargo clippy --all-targets -- -D warnings      # lint
COUNTIA_DATA_DIR=dev-data cargo run            # arrancar con una carpeta de datos de pruebas
COUNTIA_DATA_DIR=dev-data cargo run -- --navegador   # lo mismo, en el navegador en vez de en la ventana
```

En modo debug, la web se lee de `web/` en cada petición: los cambios del frontend se ven al recargar
la página, sin recompilar.

Las capturas de este README (`docs/capturas/`) se rehacen con `scripts/generar-capturas.sh`, que
arranca CountIA con un extracto ficticio en una carpeta temporal y las toma con Firefox headless
(requiere `firefox`, `node` 22+ y Pillow).

### Compilar para Windows desde Linux

Requisitos (en Arch Linux): `rustup` con el destino `x86_64-pc-windows-msvc`,
[`cargo-xwin`](https://github.com/rust-cross/cargo-xwin), `clang`, `lld`, `llvm`, `zip` y, para
probar, `wine`. La primera vez, `cargo-xwin` descarga el CRT y el SDK de Windows: hay que aceptar la
licencia de Microsoft con `XWIN_ACCEPT_LICENSE=1`.

```bash
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
XWIN_ACCEPT_LICENSE=1 scripts/build-windows.sh                # genera dist/CountIA-<versión>.zip
cargo xwin test --target x86_64-pc-windows-msvc               # ejecuta los tests en wine
```

### Publicar una versión

Las versiones se publican en GitHub Releases, firmadas con una clave ed25519 que solo tiene quien
publica (`scripts/generar-clave.sh` la crea en `~/.config/countia/`; la pública va en
`src/actualizar.rs`). Las copias instaladas buscan `ultima.json` en la última Release y solo
instalan un `.exe` cuya firma sea válida.

1. Sube la versión en `Cargo.toml` y añade su apartado en [`CHANGELOG.md`](CHANGELOG.md) (es lo que
   verá el usuario como novedades).
2. Haz commit.
3. `scripts/publicar.sh --prueba` genera y verifica todo en `dist/` sin publicar;
   `scripts/publicar.sh` crea la etiqueta, la sube y crea la Release.

### Variables de entorno

| Variable | Para qué |
|---|---|
| `COUNTIA_DATA_DIR` | Usar otra carpeta de datos (desarrollo y pruebas). |
| `COUNTIA_LOG` | Nivel de detalle del registro (`info` por defecto; p. ej. `debug`). |
| `COUNTIA_URL_ACTUALIZACIONES` | Otra dirección para las Releases (pruebas con un servidor local; la firma se comprueba igual). |

La arquitectura y las convenciones del código están descritas en [`CLAUDE.md`](CLAUDE.md).

## Estado

Versión 0.2. Funciona en Linux y en Windows (probado con wine). Falta probarlo con extractos reales de
más bancos: si el tuyo no se lee bien, abre una *issue* con un extracto **anonimizado** (cambia
nombres, conceptos e importes).

## Licencia

[MIT](LICENSE).
