//! Compilación con Tauri (`tauri-build`) y recursos del `.exe` de Windows: icono, información de
//! versión y manifiesto.
//!
//! `tauri-build` mira el sistema de destino (no `cfg(windows)`, que sería el del ordenador que
//! compila), así que también funciona al compilar para Windows desde Linux con `cargo xwin`. Con el
//! destino `msvc` enlaza estáticamente el runtime de C: el `.exe` no necesita `VCRUNTIME140.dll`.

/// Manifiesto: Windows 10, nitidez en pantallas de alta resolución y controles modernos
/// (para que los avisos de `MessageBox` y los diálogos no tengan el aspecto de Windows 95).
const MANIFIESTO: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="CountIA" version="1.0.0.0"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=assets/countia.ico");
    println!("cargo:rerun-if-changed=assets/countia.png");

    // El icono va en el recurso 32512 (el de Tauri), que también usa la bandeja (`bandeja.rs`).
    // La versión y el nombre salen de `Cargo.toml` y `tauri.conf.json`.
    let windows = tauri_build::WindowsAttributes::new()
        .window_icon_path("assets/countia.ico")
        .app_manifest(MANIFIESTO)
        .static_vc_runtime(true);
    // El CRT estático de Microsoft apunta a ficheros .pdb que no existen: sin esto, cada
    // compilación para Windows llena la salida de avisos LNK4099 inofensivos.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/IGNORE:4099");
    }
    if let Err(e) =
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
    {
        panic!("no se pudo preparar la compilación con Tauri: {e:#}");
    }
}
