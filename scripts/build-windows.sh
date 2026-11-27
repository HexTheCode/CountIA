#!/usr/bin/env bash
# Compila CountIA para Windows desde Linux y prepara el paquete para el usuario:
#   dist/CountIA-<versión>/CountIA.exe
#   dist/CountIA-<versión>/LEEME.txt
#   dist/CountIA-<versión>.zip
#
# Requisitos (Arch): rustup con el destino x86_64-pc-windows-msvc, cargo-xwin
# (cargo install --locked cargo-xwin), clang, lld, llvm y zip. La primera vez cargo-xwin descarga
# el CRT y el SDK de Windows en ~/.cache/cargo-xwin: hay que aceptar la licencia de Microsoft
# (XWIN_ACCEPT_LICENSE=1).
set -euo pipefail
cd "$(dirname "$0")/.."

DESTINO=x86_64-pc-windows-msvc

falta() {
    echo "Error: $1" >&2
    exit 1
}
cargo xwin --version >/dev/null 2>&1 || falta "falta cargo-xwin (cargo install --locked cargo-xwin)"
for p in clang lld-link llvm-objdump; do
    command -v "$p" >/dev/null || falta "falta $p (sudo pacman -S clang lld llvm)"
done
command -v zip >/dev/null || falta "falta zip (sudo pacman -S zip)"
if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$DESTINO"; then
    falta "falta el destino de Rust (rustup target add $DESTINO)"
fi

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NOMBRE="CountIA-$VERSION"

[ "${XWIN_ACCEPT_LICENSE:-}" = 1 ] || [ -d "$HOME/.cache/cargo-xwin/xwin" ] ||
    falta "cargo-xwin necesita aceptar la licencia del SDK de Windows: XWIN_ACCEPT_LICENSE=1 $0"
cargo xwin build --release --target "$DESTINO"

rm -rf "dist/$NOMBRE" "dist/$NOMBRE.zip"
mkdir -p "dist/$NOMBRE"
cp "target/$DESTINO/release/countia.exe" "dist/$NOMBRE/CountIA.exe"
# UTF-8 con BOM y finales CRLF, para que el Bloc de notas muestre bien las tildes.
{
    printf '\xEF\xBB\xBF'
    sed 's/$/\r/' assets/LEEME.txt
} >"dist/$NOMBRE/LEEME.txt"
(cd dist && zip -qr "$NOMBRE.zip" "$NOMBRE")

# Solo debe depender de DLLs que ya trae Windows 10. Sin el runtime de C ni el cargador de WebView2
# el programa no llega ni a arrancar (ni con un mensaje).
dlls=$(llvm-objdump -p "dist/$NOMBRE/CountIA.exe" | sed -n 's/.*DLL Name: //p')
if echo "$dlls" | grep -qiE '^(vcruntime.*|msvcp.*|ucrtbase|webview2loader)\.dll$'; then
    falta "el .exe depende de DLLs que no trae Windows: $(echo "$dlls" | grep -iE '^(vcruntime|msvcp|ucrtbase|webview2loader)' | tr '\n' ' ')"
fi
raras=$(echo "$dlls" |
    grep -viE '^(kernel32|kernelbase|ntdll|user32|gdi32|shell32|shlwapi|advapi32|ole32|oleaut32|combase|comctl32|comdlg32|msimg32|uxtheme|dwmapi|ws2_32|bcrypt|bcryptprimitives|crypt32|secur32|userenv|version|winmm|propsys|rpcrt4|setupapi|imm32|winspool\.drv|api-ms-win-.*)(\.dll)?$' || true)
[ -z "$raras" ] || echo "Aviso: el .exe depende de DLLs que quizá no estén en Windows: $raras" >&2

echo "Listo: dist/$NOMBRE.zip ($(du -h "dist/$NOMBRE/CountIA.exe" | cut -f1) el .exe)"
