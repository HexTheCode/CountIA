#!/usr/bin/env bash
# Rehace las capturas del README (docs/capturas/*.png) con datos FICTICIOS:
#   1. genera un extracto inventado (scripts/capturas/extracto-ficticio.py),
#   2. arranca CountIA con una carpeta de datos temporal y lo importa por la API,
#   3. hace las capturas con Firefox headless (scripts/capturas/capturar.mjs),
#   4. las recorta y reduce a 256 colores para que pesen poco.
#
# Nunca usa dev-data/ ni los datos reales. Requisitos: firefox, node 22+, curl y Pillow.
# Puertos: COUNTIA_PUERTO_CAPTURAS (8799) y COUNTIA_PUERTO_BIDI (9333).
set -euo pipefail
cd "$(dirname "$0")/.."

PUERTO=${COUNTIA_PUERTO_CAPTURAS:-8799}
BIDI=${COUNTIA_PUERTO_BIDI:-9333}
URL="http://127.0.0.1:$PUERTO"
DESTINO=docs/capturas

falta() {
    echo "Error: $1" >&2
    exit 1
}
command -v firefox >/dev/null || falta "falta firefox"
command -v node >/dev/null || falta "falta node (22 o posterior)"
command -v curl >/dev/null || falta "falta curl"
python3 -c "import PIL" 2>/dev/null || falta "falta Pillow (sudo pacman -S python-pillow)"

TMP=$(mktemp -d)
PIDS=()
limpiar() {
    for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait 2>/dev/null || true
    rm -rf "$TMP"
}
trap limpiar EXIT

# Espera hasta 20 s a que responda una URL.
esperar() {
    for _ in $(seq 40); do
        curl -s -o /dev/null "$1" && return 0
        sleep 0.5
    done
    falta "no responde $1"
}

echo "Compilando…"
cargo build --quiet

echo "Arrancando CountIA con datos ficticios en $URL…"
mkdir -p "$TMP/datos" "$TMP/firefox" "$TMP/capturas"
cat >"$TMP/datos/config.toml" <<EOF
modo = "navegador"
puerto = $PUERTO
https = false
abrir_navegador = false
buscar_actualizaciones = false
EOF
COUNTIA_DATA_DIR="$TMP/datos" COUNTIA_LOG=warn target/debug/countia &
PIDS+=($!)
esperar "$URL/api/salud"

python3 scripts/capturas/extracto-ficticio.py >"$TMP/extracto-ficticio.csv"
TOKEN=$(curl -sf -H 'X-CountIA: 1' -F "fichero=@$TMP/extracto-ficticio.csv" \
    "$URL/api/importar/previsualizar" | python3 -c 'import json, sys; print(json.load(sys.stdin)["token"])')
curl -sf -H 'X-CountIA: 1' -H 'Content-Type: application/json' -d "{\"token\":\"$TOKEN\"}" \
    "$URL/api/importar/confirmar" >/dev/null
echo "Extracto ficticio importado."

# Perfil de Firefox aparte, en español (fechas dd/mm/aaaa) y con barras de desplazamiento
# superpuestas.
cat >"$TMP/firefox/user.js" <<'EOF'
user_pref("intl.locale.requested", "es-ES");
user_pref("intl.accept_languages", "es-ES, es");
user_pref("intl.regional_prefs.use_os_locales", true);
user_pref("widget.gtk.overlay-scrollbars.enabled", true);
EOF
LANG=es_ES.UTF-8 LC_ALL=es_ES.UTF-8 firefox --headless --no-remote --profile "$TMP/firefox" \
    --remote-debugging-port "$BIDI" about:blank >/dev/null 2>&1 &
PIDS+=($!)
esperar "http://127.0.0.1:$BIDI/"

echo "Capturando:"
node scripts/capturas/capturar.mjs "$BIDI" "$URL" "$TMP/capturas" \
    resumen:900:1400:document movimientos:900:1400 reglas:900:1400

# Recorte (izquierda, arriba, derecha, abajo): se quita la franja de la barra de desplazamiento
# y, en el resumen, todo lo que hay debajo de los gráficos por categoría.
mkdir -p "$DESTINO"
python3 - "$TMP/capturas" "$DESTINO" <<'EOF'
import sys
from PIL import Image

origen, destino = sys.argv[1], sys.argv[2]
cortes = {
    "resumen": (0, 0, 1388, 1712),
    "movimientos": (0, 0, 1388, 860),
    "reglas": (0, 0, 1388, 860),
}
for nombre, corte in cortes.items():
    img = Image.open(f"{origen}/{nombre}.png").convert("RGB").crop(corte)
    img = img.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
    img.save(f"{destino}/{nombre}.png", optimize=True)
    print(f"  {destino}/{nombre}.png")
EOF
echo "Listo. Revisa las capturas antes de hacer commit."
