#!/usr/bin/env bash
# Publica una versión de CountIA en GitHub Releases, firmada para la actualización automática.
#
# Antes:
#   1. Sube la versión en Cargo.toml.
#   2. Añade su apartado en CHANGELOG.md («## 0.2.0»): es lo que verá el usuario como novedades.
#   3. Haz commit de todo.
#
# Uso:
#   scripts/publicar.sh --prueba   genera y verifica todo en dist/ sin publicar nada
#   scripts/publicar.sh            además crea la etiqueta vX.Y.Z, la sube y crea la Release
#
# La Release lleva: CountIA-X.Y.Z.zip (para instalar a mano), CountIA.exe y ultima.json (para la
# actualización automática; la app los busca en releases/latest/download/).
set -euo pipefail
cd "$(dirname "$0")/.."

falta() {
    echo "Error: $1" >&2
    exit 1
}

PRUEBA=0
[ "${1:-}" = "--prueba" ] && PRUEBA=1
CLAVE="${COUNTIA_CLAVE:-$HOME/.config/countia/clave-actualizaciones.pem}"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ETIQUETA="v$VERSION"

[ -r "$CLAVE" ] || falta "no se encuentra la clave privada $CLAVE (créala con scripts/generar-clave.sh)"
PUBLICA=$(openssl pkey -in "$CLAVE" -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n')
grep -q "CLAVE_PUBLICA: &str = \"$PUBLICA\"" src/actualizar.rs ||
    falta "la clave privada no corresponde a CLAVE_PUBLICA de src/actualizar.rs"

# Apartado «## X.Y.Z» del CHANGELOG, sin líneas en blanco al principio ni al final.
NOTAS=$(awk -v v="$VERSION" '/^## /{ if (dentro) exit; dentro = ($2 == v); next } dentro' CHANGELOG.md |
    sed -e '/./,$!d' | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}')
[ -n "$NOTAS" ] || falta "CHANGELOG.md no tiene el apartado «## $VERSION»"

if [ "$PRUEBA" = 0 ]; then
    [ -z "$(git status --porcelain)" ] || falta "hay cambios sin commit"
    ! git rev-parse -q --verify "refs/tags/$ETIQUETA" >/dev/null || falta "la etiqueta $ETIQUETA ya existe"
    gh auth status >/dev/null 2>&1 || falta "gh no está autenticado (gh auth login)"
fi

cargo test -q
scripts/build-windows.sh

EXE="dist/CountIA-$VERSION/CountIA.exe"
SHA=$(sha256sum "$EXE" | cut -d' ' -f1)
# Mismo texto que `actualizar::mensaje_firmado`.
printf 'countia-actualizacion\n%s\n%s\n' "$VERSION" "$SHA" >"dist/firmado-$VERSION.txt"
FIRMA=$(openssl pkeyutl -sign -inkey "$CLAVE" -rawin -in "dist/firmado-$VERSION.txt" | od -An -tx1 | tr -d ' \n')

VERSION="$VERSION" SHA="$SHA" FIRMA="$FIRMA" NOTAS="$NOTAS" python3 -I -c '
import json, os
e = os.environ
print(json.dumps({"version": e["VERSION"], "sha256": e["SHA"], "firma": e["FIRMA"], "notas": e["NOTAS"]},
                 ensure_ascii=False, indent=2))' >dist/ultima.json

# Verificación con el mismo código que usará la app instalada.
cargo run -q -- --verificar-actualizacion dist/ultima.json "$EXE"

if [ "$PRUEBA" = 1 ]; then
    echo "Prueba terminada (no se ha publicado nada): dist/CountIA-$VERSION.zip, $EXE, dist/ultima.json"
    exit 0
fi

git tag -a "$ETIQUETA" -m "CountIA $VERSION"
git push origin HEAD "$ETIQUETA"
gh release create "$ETIQUETA" "dist/CountIA-$VERSION.zip" "$EXE" dist/ultima.json \
    --title "CountIA $VERSION" --notes "$NOTAS" --latest
echo "Publicada: https://github.com/HexTheCode/CountIA/releases/tag/$ETIQUETA"
