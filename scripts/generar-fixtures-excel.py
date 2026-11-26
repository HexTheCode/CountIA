"""Genera las hojas de cálculo FICTICIAS de tests/fixtures (kutxabank.xls y varias_hojas.xlsx).

Los datos son inventados; solo se copia la estructura del Excel de Kutxabank (título, fila vacía,
cabecera, fila vacía, fechas como texto e importes como número). Se escribe un ODS plano, donde
se controla el tipo de cada celda, y LibreOffice lo convierte:

    python3 scripts/generar-fixtures-excel.py /tmp/fx
    soffice --headless --convert-to 'xls:MS Excel 97' --outdir tests/fixtures /tmp/fx/kutxabank.fods
    soffice --headless --convert-to 'xlsx:Calc MS Excel 2007 XML' --outdir tests/fixtures /tmp/fx/varias_hojas.fods
"""
import sys
from pathlib import Path
from xml.sax.saxutils import escape

SALIDA = Path(sys.argv[1])

CABECERA = """<?xml version="1.0" encoding="UTF-8"?>
<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
 xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
 xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
 xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"
 xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
 office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.spreadsheet">
<office:automatic-styles>
 <number:date-style style:name="F"><number:day number:style="long"/><number:text>/</number:text>
  <number:month number:style="long"/><number:text>/</number:text><number:year number:style="long"/></number:date-style>
 <style:style style:name="cf" style:family="table-cell" style:data-style-name="F"/>
</office:automatic-styles>
<office:body><office:spreadsheet>
"""
PIE = "</office:spreadsheet></office:body></office:document>\n"


def celda(v):
    if v is None:
        return "<table:table-cell/>"
    if isinstance(v, tuple) and v[0] == "fecha":  # fecha real de hoja de cálculo
        return (f'<table:table-cell table:style-name="cf" office:value-type="date" '
                f'office:date-value="{v[1]}"><text:p>{v[1]}</text:p></table:table-cell>')
    if isinstance(v, (int, float)):
        return (f'<table:table-cell office:value-type="float" office:value="{v}">'
                f'<text:p>{v}</text:p></table:table-cell>')
    return f'<table:table-cell office:value-type="string"><text:p>{escape(v)}</text:p></table:table-cell>'


def hoja(nombre, filas):
    xml = [f'<table:table table:name="{escape(nombre)}">']
    for f in filas:
        xml.append("<table:table-row>" + "".join(celda(v) for v in f) + "</table:table-row>")
    xml.append("</table:table>")
    return "\n".join(xml)


def kutxabank():
    vacia = [None] * 5
    movs = [  # fecha, concepto (con relleno como el banco), importe
        ("01/07/2026", "LIQ. DE INT.HASTA 30.06.26       ", 0),
        ("01/07/2026", "TARJ.CRDTO 0000000000000001         ", -185.76),
        ("02/07/2026", "RECIBO TELEFONICA EJEMPLO       ", -31.9),
        ("02/07/2026", "ENVIO BIZUM clase practica      ", 40),
        ("03/07/2026", "IMPUESTO DE HACIENDA TASAS ORG. AUTONO 7915000", -94.05),
        ("03/07/2026", "ING.CAJERO I                        ", 1000),
        ("06/07/2026", "OP.NET alquiler                 ", -650),
        ("07/07/2026", "TRASPASO A 000000000                ", -5),
        ("09/07/2026", "TRANSF. 0000 EJEMPLO SL         ", 121.5),
        ("10/07/2026", "RECIBO SEGURO VEHICULO EJEMPLO  ", -1245.6),
    ]
    saldo_cent = 862093
    filas = [vacia] * 4 + [["Movimientos de cuenta", None, None, None, None], vacia,
                           ["fecha", "concepto", "fecha valor", "importe", "saldo"], vacia]
    for fecha, concepto, importe in movs:
        saldo_cent += round(importe * 100)
        filas.append([fecha, concepto, fecha, importe, saldo_cent / 100])
    return hoja("Listado", filas)


def varias_hojas():
    resumen = hoja("Resumen", [["Extracto de ejemplo"], ["Titular", "EJEMPLO SL"], ["Saldo", 1500.25]])
    movs = hoja("Movimientos", [
        ["Fecha operación", "Concepto", "Importe", "Saldo"],
        [("fecha", "2026-11-02"), "TRANSFERENCIA DE CLIENTE EJEMPLO", 300, 1800.25],
        [("fecha", "2026-11-03"), "RECIBO LUZ EJEMPLO", -45.37, 1754.88],
        [("fecha", "2026-11-04"), "BIZUM DE ANA EJEMPLO", 12.5, 1767.38],
    ])
    return resumen + "\n" + movs


for nombre, contenido in [("kutxabank.fods", kutxabank()), ("varias_hojas.fods", varias_hojas())]:
    (SALIDA / nombre).write_text(CABECERA + contenido + PIE, encoding="utf-8")
    print("escrito", SALIDA / nombre)
