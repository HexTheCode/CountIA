//! Recursos del `.exe` de Windows: icono, información de versión y manifiesto.
//!
//! Se comprueba el sistema de destino (no `cfg(windows)`, que sería el del ordenador que compila)
//! para que también funcione al compilar para Windows desde Linux con mingw-w64.

/// Manifiesto: Windows 10, nitidez en pantallas de alta resolución y controles modernos
/// (para que los avisos de `MessageBox` no tengan el aspecto de Windows 95).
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
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/countia.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // El icono con id 1 es el del `.exe`; la bandeja lo carga con `Icon::from_resource(1, …)`.
    res.set_icon("assets/countia.ico")
        .set("ProductName", "CountIA")
        .set("FileDescription", "CountIA - contabilidad local")
        .set("OriginalFilename", "CountIA.exe")
        .set("InternalName", "CountIA")
        .set_language(0x0C0A) // español (España, alfabetización internacional)
        .set_manifest(MANIFIESTO);
    if let Err(e) = res.compile() {
        panic!("no se pudieron compilar los recursos de Windows (¿falta mingw-w64?): {e}");
    }
}
