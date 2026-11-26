#!/usr/bin/env bash
# Compila CountIA para Windows desde Linux y prepara el paquete para el usuario:
#   dist/CountIA-<versión>/CountIA.exe
#   dist/CountIA-<versión>/LEEME.txt
#   dist/CountIA-<versión>.zip
#
# Requisitos (Arch): mingw-w64-gcc, rustup con el destino x86_64-pc-windows-gnu y zip.
set -euo pipefail
cd "$(dirname "$0")/.."

DESTINO=x86_64-pc-windows-gnu

falta() {
    echo "Error: $1" >&2
    exit 1
}
command -v x86_64-w64-mingw32-gcc >/dev/null || falta "falta mingw-w64 (sudo pacman -S mingw-w64-gcc)"
command -v zip >/dev/null || falta "falta zip (sudo pacman -S zip)"
if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$DESTINO"; then
    falta "falta el destino de Rust (rustup target add $DESTINO)"
fi

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NOMBRE="CountIA-$VERSION"

cargo build --release --target "$DESTINO"

rm -rf "dist/$NOMBRE" "dist/$NOMBRE.zip"
mkdir -p "dist/$NOMBRE"
cp "target/$DESTINO/release/countia.exe" "dist/$NOMBRE/CountIA.exe"
# UTF-8 con BOM y finales CRLF, para que el Bloc de notas muestre bien las tildes.
{
    printf '\xEF\xBB\xBF'
    sed 's/$/\r/' assets/LEEME.txt
} >"dist/$NOMBRE/LEEME.txt"
(cd dist && zip -qr "$NOMBRE.zip" "$NOMBRE")

# Solo debe depender de DLLs que ya trae Windows 10.
if command -v x86_64-w64-mingw32-objdump >/dev/null; then
    raras=$(x86_64-w64-mingw32-objdump -p "dist/$NOMBRE/CountIA.exe" | sed -n 's/.*DLL Name: //p' |
        grep -viE '^(kernel32|ntdll|user32|gdi32|shell32|shlwapi|advapi32|ole32|oleaut32|combase|comctl32|msimg32|uxtheme|dwmapi|ws2_32|bcrypt|bcryptprimitives|crypt32|secur32|userenv|api-ms-win-.*)\.dll$' || true)
    [ -z "$raras" ] || echo "Aviso: el .exe depende de DLLs que quizá no estén en Windows: $raras" >&2
fi

echo "Listo: dist/$NOMBRE.zip ($(du -h "dist/$NOMBRE/CountIA.exe" | cut -f1) el .exe)"
