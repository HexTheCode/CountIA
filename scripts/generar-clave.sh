#!/usr/bin/env bash
# Genera la clave ed25519 con la que se firman las actualizaciones de CountIA.
#
# - La clave PRIVADA se guarda en ~/.config/countia/clave-actualizaciones.pem (permisos 600).
#   No se sube nunca al repositorio. Haz una copia de seguridad en un sitio seguro: si se pierde,
#   las copias instaladas no aceptarán actualizaciones firmadas con otra clave.
# - La clave PÚBLICA (hex) se imprime para copiarla en CLAVE_PUBLICA de src/actualizar.rs.
#
# Uso: scripts/generar-clave.sh            (no sobrescribe una clave existente)
set -euo pipefail

CLAVE="${COUNTIA_CLAVE:-$HOME/.config/countia/clave-actualizaciones.pem}"

if [ -e "$CLAVE" ]; then
    echo "Ya existe una clave en $CLAVE; no se sobrescribe." >&2
else
    mkdir -p "$(dirname "$CLAVE")"
    (umask 077 && openssl genpkey -algorithm ed25519 -out "$CLAVE")
    echo "Clave privada creada en $CLAVE (haz una copia de seguridad)." >&2
fi

# La clave pública en DER termina con los 32 bytes de la clave en bruto.
echo "Clave pública (para src/actualizar.rs):" >&2
openssl pkey -in "$CLAVE" -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n'
echo
