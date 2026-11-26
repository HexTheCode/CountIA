/* Vista "Resumen": totales por categoría y por mes, con gráficos y tabla cruzada. */
'use strict';

(() => {
  const { h, vaciar, api, intentar, euros, claseImporte, query } = CountIA;

  const estado = { atajo: 'anio', desde: '', hasta: '' };
  [estado.desde, estado.hasta] = CountIA.rango('anio');

  /** Enlace a la tabla de movimientos con un filtro. */
  function enlaceMovimientos(texto, filtro) {
    return h('a', { href: '#movimientos?' + query({ desde: estado.desde, hasta: estado.hasta, ...filtro }) }, texto);
  }

  async function render(cont) {
    const cuerpo = h('div');
    const exportar = h('a', { class: 'boton', href: '#', download: '' }, '⬇ Exportar movimientos del periodo (CSV)');
    const periodo = CountIA.selectorPeriodo(estado, () => cargar());

    cont.append(
      h('h1', {}, 'Resumen'),
      h('div', { class: 'tarjeta' },
        periodo.atajos,
        h('div', { class: 'barra-acciones' }, h('div', { class: 'fila-form' }, ...periodo.campos), exportar)),
      cuerpo);

    async function cargar() {
      const filtro = { desde: estado.desde, hasta: estado.hasta };
      exportar.href = '/api/movimientos/exportar.csv?' + query(filtro);
      const r = await intentar(() => api('GET', '/api/resumen?' + query(filtro)));
      if (!r) return;
      vaciar(cuerpo);
      if (!r.totales.n) {
        cuerpo.append(h('div', { class: 'tarjeta' }, h('p', { class: 'vacio' }, 'No hay movimientos en este periodo.')));
        return;
      }
      cuerpo.append(
        h('div', { class: 'cifras' },
          cifra('Ingresos', euros(r.totales.ingresos_cent), 'ingreso'),
          cifra('Gastos', euros(r.totales.gastos_cent), 'gasto'),
          cifra('Resultado', euros(r.totales.neto_cent, true), claseImporte(r.totales.neto_cent)),
          cifra('Movimientos', r.totales.n.toLocaleString('es-ES'), '')),
        tarjetaMeses(r.por_mes),
        h('div', { class: 'rejilla-2' },
          tarjetaBarras('Ingresos por categoría', r.por_categoria, 'ingresos_cent', 1),
          tarjetaBarras('Gastos por categoría', r.por_categoria, 'gastos_cent', -1)),
        tablaCategorias(r),
        tablaCruzada(r));
    }

    await cargar();
  }

  function tarjetaMeses(meses) {
    return h('div', { class: 'tarjeta' },
      h('h2', {}, 'Ingresos y gastos por mes'),
      h('div', { class: 'leyenda' },
        h('span', {}, h('i', { style: 'background: var(--ingreso)' }), 'Ingresos'),
        h('span', {}, h('i', { style: 'background: var(--gasto)' }), 'Gastos')),
      h('div', { class: 'grafico' }, CountIAGrafico.barrasMensuales(meses)),
      h('div', { class: 'tabla-contenedor' }, h('table', {},
        h('thead', {}, h('tr', {},
          h('th', {}, 'Mes'), h('th', { class: 'num' }, 'Ingresos'), h('th', { class: 'num' }, 'Gastos'),
          h('th', { class: 'num' }, 'Resultado'), h('th', { class: 'num' }, 'Movimientos'))),
        h('tbody', {}, meses.map(m => h('tr', {},
          h('td', {}, CountIA.mes(m.mes)),
          h('td', { class: 'num ingreso' }, euros(m.ingresos_cent)),
          h('td', { class: 'num gasto' }, euros(m.gastos_cent)),
          h('td', { class: 'num ' + claseImporte(m.neto_cent) }, euros(m.neto_cent, true)),
          h('td', { class: 'num' }, String(m.n))))))));
  }

  function tarjetaBarras(titulo, cats, campo, signo) {
    const filas = cats
      .filter(c => c[campo] * signo > 0)
      .map(c => ({ nombre: c.nombre, color: c.color, valor_cent: c[campo] * signo }))
      .sort((a, b) => b.valor_cent - a.valor_cent);
    return h('div', { class: 'tarjeta' },
      h('h2', {}, titulo),
      filas.length
        ? h('div', { class: 'grafico' }, CountIAGrafico.barrasHorizontales(filas))
        : h('p', { class: 'vacio' }, 'Nada en este periodo.'));
  }

  function tablaCategorias(r) {
    const filtroCat = c => ({ categoria: c.categoria_id === null ? 'sin' : c.categoria_id });
    return h('div', { class: 'tarjeta' },
      h('h2', {}, 'Totales por categoría'),
      h('p', { class: 'ayuda' }, 'Pulsa en una categoría para ver sus movimientos.'),
      h('div', { class: 'tabla-contenedor' }, h('table', {},
        h('thead', {}, h('tr', {},
          h('th', {}, 'Categoría'), h('th', { class: 'num' }, 'Ingresos'), h('th', { class: 'num' }, 'Gastos'),
          h('th', { class: 'num' }, 'Neto'), h('th', { class: 'num' }, 'Movimientos'))),
        h('tbody', {}, r.por_categoria.map(c => h('tr', {},
          h('td', {}, h('span', { class: 'punto-color', style: `background:${c.color}` }),
            enlaceMovimientos(c.nombre, filtroCat(c))),
          h('td', { class: 'num ingreso' }, c.ingresos_cent ? euros(c.ingresos_cent) : ''),
          h('td', { class: 'num gasto' }, c.gastos_cent ? euros(c.gastos_cent) : ''),
          h('td', { class: 'num ' + claseImporte(c.neto_cent) }, euros(c.neto_cent, true)),
          h('td', { class: 'num' }, String(c.n))))),
        h('tfoot', {}, h('tr', {},
          h('th', {}, 'Total'),
          h('th', { class: 'num ingreso' }, euros(r.totales.ingresos_cent)),
          h('th', { class: 'num gasto' }, euros(r.totales.gastos_cent)),
          h('th', { class: 'num ' + claseImporte(r.totales.neto_cent) }, euros(r.totales.neto_cent, true)),
          h('th', { class: 'num' }, String(r.totales.n)))))));
  }

  /** Categorías en filas, meses en columnas (neto). */
  function tablaCruzada(r) {
    const meses = r.por_mes.map(m => m.mes);
    const clave = (mes, cat) => `${mes}|${cat === null ? 'sin' : cat}`;
    const valores = new Map(r.matriz.map(c => [clave(c.mes, c.categoria_id), c.neto_cent]));
    const celda = v => v === undefined
      ? h('td', { class: 'num' }, '')
      : h('td', { class: 'num ' + claseImporte(v) }, euros(v));
    return h('div', { class: 'tarjeta' },
      h('h2', {}, 'Resultado por categoría y mes'),
      h('div', { class: 'tabla-contenedor' }, h('table', {},
        h('thead', {}, h('tr', {},
          h('th', {}, 'Categoría'), meses.map(m => h('th', { class: 'num' }, CountIA.mes(m, true))),
          h('th', { class: 'num' }, 'Total'))),
        h('tbody', {}, r.por_categoria.map(c => h('tr', {},
          h('td', {}, h('span', { class: 'punto-color', style: `background:${c.color}` }), c.nombre),
          meses.map(m => celda(valores.get(clave(m, c.categoria_id)))),
          h('td', { class: 'num ' + claseImporte(c.neto_cent) }, h('strong', {}, euros(c.neto_cent)))))),
        h('tfoot', {}, h('tr', {},
          h('th', {}, 'Total'),
          r.por_mes.map(m => h('th', { class: 'num ' + claseImporte(m.neto_cent) }, euros(m.neto_cent))),
          h('th', { class: 'num ' + claseImporte(r.totales.neto_cent) }, euros(r.totales.neto_cent)))))));
  }

  function cifra(titulo, valor, clase) {
    return h('div', { class: 'cifra' },
      h('div', { class: 'titulo' }, titulo),
      h('div', { class: 'valor ' + clase }, valor));
  }

  CountIA.registrarVista('resumen', { titulo: 'Resumen', render });
})();
