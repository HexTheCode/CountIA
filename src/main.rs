// Sin ventana de consola en Windows (solo en release, para poder ver los logs al desarrollar).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = countia::app::ejecutar(args) {
        // Cada causa en su párrafo: en Windows se muestra en una ventana de aviso.
        let texto = e
            .chain()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("\n\n");
        countia::plataforma::mensaje(&texto, true);
        std::process::exit(1);
    }
}
