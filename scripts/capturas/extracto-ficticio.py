#!/usr/bin/env python3
"""Escribe en la salida estándar un extracto FICTICIO (CSV) de una autoescuela, de junio a
noviembre de 2026, para las capturas del README. Los nombres, conceptos e importes son inventados;
la semilla fija hace que las capturas salgan siempre iguales.
"""
import datetime
import random

random.seed(7)
NOMBRES = ["LUCIA FERNANDEZ", "PEDRO GOMEZ", "MARTA RUIZ", "JAVIER LOPEZ", "ANA SANCHEZ",
           "DAVID MORENO", "SARA JIMENEZ", "PABLO NAVARRO", "ELENA TORRES", "IKER ETXEBERRIA",
           "NEREA GARCIA", "UNAI PEREZ"]


def euros(centimos):
    """Céntimos → «-1.234,56»."""
    signo = "-" if centimos < 0 else ""
    c = abs(centimos)
    return f"{signo}{c // 100:,}".replace(",", ".") + f",{c % 100:02d}"


movs = []
for mes in range(6, 12):
    dia = lambda d: datetime.date(2026, mes, d)  # noqa: E731
    dias = [dia(d) for d in range(1, 29)]

    def varios(n_min, n_max, concepto, importe):
        for _ in range(random.randint(n_min, n_max)):
            movs.append((random.choice(dias), concepto(), importe()))

    # Ingresos
    varios(14, 20, lambda: f"BIZUM DE {random.choice(NOMBRES)} CLASES PRACTICAS",
           lambda: random.choice([3000, 6000, 9000, 15000]))
    varios(4, 7, lambda: f"TRANSFERENCIA DE {random.choice(NOMBRES)} MATRICULA PERMISO B",
           lambda: random.choice([35000, 39000, 45000]))
    varios(2, 4, lambda: "INGRESO EFECTIVO CAJERO 0123", lambda: random.randint(20, 80) * 1000)
    varios(8, 14, lambda: "TPV VENTAS TARJETA COMERCIO 4455", lambda: random.randint(30, 250) * 100)
    # Gastos
    varios(5, 9, lambda: "TASA DGT MODELO 791 EXAMEN", lambda: -2887)
    movs.append((dia(2), "RECIBO ALQUILER LOCAL CALLE MAYOR", -95000))
    movs.append((dia(5), "RECIBO SEGURO VEHICULOS AUTOESCUELA", -41250))
    movs.append((dia(10), "ADEUDO ELECTRICIDAD LOCAL", -random.randint(6000, 11000)))
    movs.append((dia(12), "TARJETA GASOLINERA COMBUSTIBLE", -random.randint(25000, 42000)))
    movs.append((dia(20), "TARJETA GASOLINERA COMBUSTIBLE", -random.randint(20000, 38000)))
    movs.append((dia(28), "TRANSFERENCIA NOMINA PROFESOR", -165000))
    movs.append((dia(28), "COMISION MANTENIMIENTO CUENTA", -1200))
    if mes in (7, 10):  # sin regla: sale como «Sin clasificar»
        movs.append((dia(15), "TALLER REPARACION VEHICULO 2", -random.randint(20000, 60000)))

movs.sort(key=lambda m: m[0])
saldo = 820000
print("Fecha;Concepto;Importe;Saldo")
for fecha, concepto, importe in movs:
    saldo += importe
    print(f"{fecha:%d/%m/%Y};{concepto};{euros(importe)};{euros(saldo)}")
