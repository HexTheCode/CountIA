"""Genera las plantillas de factura FICTICIAS de tests/fixtures (plantilla_factura.xlsx y .odt).

Los datos son inventados. El .xlsx se escribe directamente con openpyxl (celdas combinadas,
negrita, bordes, relleno). El .odt se escribe como ODT plano (.fodt) y LibreOffice lo convierte,
para que el fichero sea como los que guarda Writer (imagen en Pictures/, estilos automáticos…):

    python3 scripts/generar-fixtures-plantillas.py /tmp/fx
    cp /tmp/fx/plantilla_factura.xlsx tests/fixtures/
    soffice --headless --convert-to odt --outdir tests/fixtures /tmp/fx/plantilla_factura.fodt

Requiere openpyxl (pip install openpyxl).
"""
import base64
import sys
import zlib
import struct
from pathlib import Path

from openpyxl import Workbook
from openpyxl.styles import Border, Font, PatternFill, Side, Alignment

SALIDA = Path(sys.argv[1])
SALIDA.mkdir(parents=True, exist_ok=True)


def xlsx():
    wb = Workbook()
    ws = wb.active
    ws.title = "Factura"
    ws.merge_cells("A1:E1")
    ws["A1"] = "FACTURA {{numero}}"
    ws["A1"].font = Font(bold=True, size=18, color="1F3A5F")
    ws["A1"].alignment = Alignment(horizontal="center")
    ws["A3"] = "Emisor:"
    ws["B3"] = "{{emisor_nombre}}"
    ws["A4"] = "Cliente:"
    ws["B4"] = "{{cliente_nombre}}"
    ws["D3"] = "Fecha:"
    ws["E3"] = "{{fecha}}"
    fino = Side(style="thin", color="000000")
    cab = ["Concepto", "Cantidad", "Precio", "IVA %", "Importe"]
    for i, t in enumerate(cab):
        c = ws.cell(row=6, column=i + 1, value=t)
        c.font = Font(bold=True, color="FFFFFF")
        c.fill = PatternFill("solid", fgColor="1F3A5F")
    fila = ["{{linea.concepto}}", "{{linea.cantidad}}", "{{linea.precio}}",
            "{{linea.iva_pct}}", "{{linea.importe}}"]
    for i, t in enumerate(fila):
        c = ws.cell(row=7, column=i + 1, value=t)
        c.border = Border(bottom=fino)
    ws["D9"] = "Base imponible"
    ws["E9"] = "{{base}}"
    ws["D10"] = "IVA {{iva.tipo}} %"
    ws["E10"] = "{{iva.cuota}}"
    ws["D11"] = "TOTAL"
    ws["D11"].font = Font(bold=True)
    ws["E11"] = "{{total}}"
    ws["E11"].font = Font(bold=True)
    ws["A13"] = 12.5  # Un número cualquiera, para comprobar el formato.
    hoja2 = wb.create_sheet("Notas")
    hoja2["A1"] = "Hoja que no se usa"
    wb.save(SALIDA / "plantilla_factura.xlsx")


def png_1x1():
    """PNG de 1×1 píxel azul."""
    def trozo(tipo, datos):
        c = struct.pack(">I", len(datos)) + tipo + datos
        return c + struct.pack(">I", zlib.crc32(tipo + datos) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    idat = zlib.compress(b"\x00\x1f\x3a\x5f")
    return b"\x89PNG\r\n\x1a\n" + trozo(b"IHDR", ihdr) + trozo(b"IDAT", idat) + trozo(b"IEND", b"")


FODT = """<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
 xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0"
 xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
 xmlns:xlink="http://www.w3.org/1999/xlink"
 xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0"
 office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text">
<office:automatic-styles>
 <style:style style:name="Centro" style:family="paragraph">
  <style:paragraph-properties fo:text-align="center"/>
  <style:text-properties fo:font-size="18pt" fo:font-weight="bold" fo:color="#1f3a5f"/>
 </style:style>
 <style:style style:name="Rojo" style:family="text">
  <style:text-properties fo:color="#c00000"/>
 </style:style>
 <style:style style:name="Negrita" style:family="text">
  <style:text-properties fo:font-weight="bold"/>
 </style:style>
 <style:style style:name="Celda" style:family="table-cell">
  <style:table-cell-properties fo:border="0.5pt solid #000000" fo:padding="0.1cm"/>
 </style:style>
</office:automatic-styles>
<office:master-styles>
 <style:master-page style:name="Standard">
  <style:footer><text:p>Pie de página: {{emisor_email}}</text:p></style:footer>
 </style:master-page>
</office:master-styles>
<office:body><office:text>
 <text:p><draw:frame draw:name="Logo" svg:width="2cm" svg:height="2cm" text:anchor-type="as-char"><draw:image><office:binary-data>LOGO</office:binary-data></draw:image></draw:frame></text:p>
 <text:h text:outline-level="1">Factura {{numero}}</text:h>
 <text:p text:style-name="Centro">Autoescuela Ficticia &amp; Asociados</text:p>
 <text:p>Cliente: {{cliente_<text:span text:style-name="Rojo">nombre</text:span>}}<text:line-break/>NIF: {{cliente_nif}}</text:p>
 <text:p/>
 <table:table table:name="Lineas">
  <table:table-column table:number-columns-repeated="3"/>
  <table:table-header-rows>
   <table:table-row>
    <table:table-cell table:style-name="Celda"><text:p><text:span text:style-name="Negrita">Concepto</text:span></text:p></table:table-cell>
    <table:table-cell table:style-name="Celda"><text:p>Cantidad</text:p></table:table-cell>
    <table:table-cell table:style-name="Celda"><text:p>Importe</text:p></table:table-cell>
   </table:table-row>
  </table:table-header-rows>
  <table:table-row>
   <table:table-cell table:style-name="Celda"><text:p>{{linea.concepto}}</text:p></table:table-cell>
   <table:table-cell table:style-name="Celda"><text:p>{{linea.cantidad}}</text:p></table:table-cell>
   <table:table-cell table:style-name="Celda"><text:p>{{linea.importe}}</text:p></table:table-cell>
  </table:table-row>
  <table:table-row>
   <table:table-cell table:style-name="Celda" table:number-columns-spanned="2"><text:p>Total</text:p></table:table-cell>
   <table:covered-table-cell/>
   <table:table-cell table:style-name="Celda"><text:p>{{total}}</text:p></table:table-cell>
  </table:table-row>
 </table:table>
 <text:list>
  <text:list-item><text:p>Pago en {{vencimiento}}</text:p></text:list-item>
 </text:list>
</office:text></office:body>
</office:document>
"""


def fodt():
    logo = base64.b64encode(png_1x1()).decode()
    (SALIDA / "plantilla_factura.fodt").write_text(FODT.replace("LOGO", logo), encoding="utf-8")


xlsx()
fodt()
print(f"Escrito en {SALIDA}")
