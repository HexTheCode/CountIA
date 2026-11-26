/* Vista "Movimientos": tabla con filtros, totales, paginación, ordenación y reclasificación. */
'use strict';

(() => {
  const { h, vaciar, api, aviso, intentar, euros, claseImporte, fecha, query } = CountIA;

  // Se conserva mientras la página está abierta (al cambiar de pestaña y volver).
  const estado = {
    desde: '', hasta: '', atajo: 'todo', categoria: '', tipo: '', q: '',
    orden: 'fecha', dir: 'desc', pagina: 1, tam: 50,
  };

  /** Parámetros del filtro actual (sin paginación), compartidos con la exportación. */
  function filtro() {
    return { desde: estado.desde, hasta: estado.hasta, categoria: estado.categoria, tipo: estado.tipo, q: estado.q };
  }

  async function render(cont) {
    // Filtros que llegan desde otra vista: #movimientos?categoria=3&desde=…
    const params = new URLSearchParams(location.hash.split('?')[1] || '');
    if ([...params.keys()].length) {
      for (const k of ['desde', 'hasta', 'categoria', 'tipo', 'q']) estado[k] = params.get(k) || '';
      estado.atajo = null;
      estado.pagina = 1;
      history.replaceState(null, '', '#movimientos');
    }
    const cats = await CountIA.categorias(true);

    const tabla = h('div', { class: 'tabla-contenedor' });
    const cifras = h('div', { class: 'cifras' });
    // Los mismos controles encima y debajo de la tabla, para no tener que bajar hasta el final.
    const paginacionArriba = h('div', { class: 'paginacion arriba' });
    const paginacionAbajo = h('div', { class: 'paginacion' });
    const enlaceExportar = h('a', { class: 'boton', href: '#', download: '' }, '⬇ Exportar a Excel (CSV)');

    let temporizador = null;
    const recargar = (volverAPrimera = true) => {
      if (volverAPrimera) estado.pagina = 1;
      cargar();
    };

    const periodo = CountIA.selectorPeriodo(estado, recargar);

    const selCat = CountIA.selectCategorias(cats, estado.categoria || '',
      [['', 'Todas las categorías'], ['sin', 'Sin clasificar']]);
    selCat.addEventListener('change', () => { estado.categoria = selCat.value; recargar(); });

    const selTipo = h('select', {},
      h('option', { value: '' }, 'Ingresos y gastos'),
      h('option', { value: 'ingreso' }, 'Solo ingresos'),
      h('option', { value: 'gasto' }, 'Solo gastos'));
    selTipo.value = estado.tipo;
    selTipo.addEventListener('change', () => { estado.tipo = selTipo.value; recargar(); });

    const buscar = h('input', {
      type: 'search', value: estado.q, placeholder: 'Concepto o importe…', size: 22,
    });
    buscar.addEventListener('input', () => {
      clearTimeout(temporizador);
      temporizador = setTimeout(() => { estado.q = buscar.value.trim(); recargar(); }, 350);
    });

    const limpiar = h('button', {
      type: 'button',
      onclick: () => {
        Object.assign(estado, { desde: '', hasta: '', atajo: 'todo', categoria: '', tipo: '', q: '', pagina: 1 });
        CountIA.navegar();
      },
    }, 'Quitar filtros');

    cont.append(
      h('h1', {}, 'Movimientos'),
      h('div', { class: 'tarjeta' },
        periodo.atajos,
        h('div', { class: 'fila-form' },
          ...periodo.campos,
          h('div', { class: 'campo' }, h('label', {}, 'Categoría'), selCat),
          h('div', { class: 'campo' }, h('label', {}, 'Tipo'), selTipo),
          h('div', { class: 'campo' }, h('label', {}, 'Buscar'), buscar),
          limpiar)),
      cifras,
      h('div', { class: 'tarjeta' },
        h('div', { class: 'barra-acciones' },
          h('span', { class: 'ayuda' }, 'Pulsa en el título de una columna para ordenar. ',
            'Cambia la categoría de un movimiento con su desplegable.'),
          enlaceExportar),
        paginacionArriba,
        tabla,
        paginacionAbajo));

    async function cargar() {
      const q = query({ ...filtro(), orden: estado.orden, dir: estado.dir, pagina: estado.pagina, tam: estado.tam });
      enlaceExportar.href = '/api/movimientos/exportar.csv?' + query(filtro());
      const datos = await intentar(() => api('GET', '/api/movimientos?' + q));
      if (!datos) return;
      estado.pagina = datos.pagina;
      pintarCifras(datos);
      pintarTabla(datos);
      pintarPaginacion(datos);
    }

    function pintarCifras(d) {
      vaciar(cifras).append(
        cifra('Ingresos', euros(d.ingresos_cent), 'ingreso'),
        cifra('Gastos', euros(d.gastos_cent), 'gasto'),
        cifra('Resultado', euros(d.neto_cent, true), claseImporte(d.neto_cent)),
        cifra('Movimientos', d.total.toLocaleString('es-ES'), ''));
    }

    function cabecera(texto, clave, num) {
      const activa = estado.orden === clave;
      const flecha = activa ? (estado.dir === 'asc' ? ' ▲' : ' ▼') : '';
      return h('th', {
        class: 'ordenable' + (num ? ' num' : ''),
        'aria-sort': activa ? (estado.dir === 'asc' ? 'ascending' : 'descending') : 'none',
        tabindex: '0',
        onclick: () => ordenar(clave),
        onkeydown: e => { if (e.key === 'Enter') ordenar(clave); },
      }, texto + flecha);
    }

    function ordenar(clave) {
      if (estado.orden === clave) estado.dir = estado.dir === 'asc' ? 'desc' : 'asc';
      else { estado.orden = clave; estado.dir = clave === 'concepto' || clave === 'categoria' ? 'asc' : 'desc'; }
      recargar(false);
    }

    function pintarTabla(d) {
      vaciar(tabla);
      if (!d.filas.length) {
        tabla.append(h('p', { class: 'vacio' },
          d.total === 0 && !estado.q && !estado.categoria && !estado.tipo && !estado.desde && !estado.hasta
            ? 'Todavía no hay movimientos. Ve a «Importar extracto» para cargar el primero.'
            : 'No hay movimientos con estos filtros.'));
        return;
      }
      tabla.append(h('table', {},
        h('thead', {}, h('tr', {},
          cabecera('Fecha', 'fecha'),
          cabecera('Concepto', 'concepto'),
          cabecera('Categoría', 'categoria'),
          cabecera('Importe', 'importe', true),
          cabecera('Saldo', 'saldo', true),
          h('th', {}, ''))),
        h('tbody', {}, d.filas.map(filaMovimiento))));
    }

    function filaMovimiento(m) {
      const tr = h('tr');
      const pintar = (m) => {
        vaciar(tr).append(
          h('td', { class: 'fecha' }, fecha(m.fecha)),
          h('td', { class: 'concepto' }, m.concepto, m.nota ? h('span', { class: 'nota' }, '📝 ' + m.nota) : null),
          h('td', {}, celdaCategoria(m, pintar)),
          h('td', { class: 'num ' + claseImporte(m.importe_cent) }, euros(m.importe_cent)),
          h('td', { class: 'num' }, euros(m.saldo_cent)),
          h('td', {}, h('button', {
            type: 'button', class: 'pequeno', title: 'Añadir o cambiar una nota',
            onclick: async () => {
              const nota = prompt('Nota para este movimiento (déjala vacía para borrarla):', m.nota || '');
              if (nota === null) return;
              const r = await intentar(() => api('PATCH', `/api/movimientos/${m.id}`, { nota }));
              if (r) pintar(r);
            },
          }, '📝 Nota')));
      };
      pintar(m);
      return tr;
    }

    function celdaCategoria(m, repintar) {
      const sel = CountIA.selectCategorias(cats, m.categoria_id === null ? 'sin' : m.categoria_id,
        [['sin', '— Sin clasificar —']]);
      sel.setAttribute('aria-label', 'Categoría de ' + m.concepto);
      if (m.color) sel.style.borderLeft = `6px solid ${m.color}`;
      sel.addEventListener('change', async () => {
        const r = await intentar(() => api('PATCH', `/api/movimientos/${m.id}`, { categoria: sel.value === 'sin' ? 'sin' : Number(sel.value) }));
        if (r) { aviso('Categoría cambiada'); repintar(r); }
      });
      const celda = h('div', { class: 'celda-categoria' }, sel);
      if (m.origen === 'manual') {
        celda.append(
          h('span', { class: 'etiqueta aviso', title: 'Clasificado a mano: las reglas no lo cambian' }, '✋ a mano'),
          h('button', {
            type: 'button', class: 'pequeno', title: 'Volver a clasificar con las reglas',
            onclick: async () => {
              const r = await intentar(() => api('PATCH', `/api/movimientos/${m.id}`, { categoria: 'auto' }));
              if (r) { aviso('Vuelve a clasificarse con las reglas'); repintar(r); }
            },
          }, '↺ Automática'));
      }
      return celda;
    }

    function pintarPaginacion(d) {
      const ir = p => { estado.pagina = p; cargar(); window.scrollTo({ top: 0, behavior: 'smooth' }); };
      for (const zona of [paginacionArriba, paginacionAbajo]) {
        vaciar(zona);
        if (d.paginas <= 1) continue;
        zona.append(
          h('button', { type: 'button', disabled: d.pagina <= 1, onclick: () => ir(1) }, '⏮ Primera'),
          h('button', { type: 'button', disabled: d.pagina <= 1, onclick: () => ir(d.pagina - 1) }, '◀ Anterior'),
          h('span', {}, `Página ${d.pagina} de ${d.paginas}`),
          h('button', { type: 'button', disabled: d.pagina >= d.paginas, onclick: () => ir(d.pagina + 1) }, 'Siguiente ▶'),
          h('button', { type: 'button', disabled: d.pagina >= d.paginas, onclick: () => ir(d.paginas) }, 'Última ⏭'));
      }
    }

    await cargar();
  }

  function cifra(titulo, valor, clase) {
    return h('div', { class: 'cifra' },
      h('div', { class: 'titulo' }, titulo),
      h('div', { class: 'valor ' + clase }, valor));
  }

  CountIA.registrarVista('movimientos', { titulo: 'Movimientos', render });
})();
