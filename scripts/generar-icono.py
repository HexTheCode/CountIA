#!/usr/bin/env python3
"""Genera el icono PROVISIONAL de CountIA (assets/countia.ico y assets/countia.png).

Requiere Pillow. Se sustituirá por el icono definitivo cuando esté disponible.
"""
from pathlib import Path
from PIL import Image, ImageDraw

RAIZ = Path(__file__).resolve().parent.parent
N = 1024  # se dibuja grande y se reduce para suavizar bordes

img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
# Fondo: cuadrado redondeado azul
d.rounded_rectangle([40, 40, N - 40, N - 40], radius=200, fill=(29, 78, 216, 255))
# "C" blanca: anillo con hueco a la derecha
cx, cy, r_ext, grosor = N // 2, N // 2, 330, 120
d.arc([cx - r_ext, cy - r_ext, cx + r_ext, cy + r_ext], start=45, end=315,
      fill=(255, 255, 255, 255), width=grosor)
# Tres barras verdes crecientes dentro de la C
base = cy + 150
for i, alto in enumerate((120, 200, 290)):
    x = cx - 150 + i * 105
    d.rounded_rectangle([x, base - alto, x + 75, base], radius=18, fill=(74, 222, 128, 255))

assets = RAIZ / "assets"
assets.mkdir(exist_ok=True)
img.resize((256, 256), Image.LANCZOS).save(assets / "countia.png")
img.save(assets / "countia.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("Icono generado en", assets)
