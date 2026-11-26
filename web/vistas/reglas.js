/* Vista "Reglas y categorías": alta, baja y edición; probar y reaplicar reglas. */
'use strict';

(() => {
  const { h, vaciar, api, aviso, intentar } = CountIA;

  const TIPOS = [['contiene', 'Contiene'], ['empieza', 'Empieza por'], ['regex', 'Expresión regular']];
  const SIGNOS = [['ambos', 'Ingresos y gastos'], ['ingreso', 'Solo ingresos'], ['gasto', 'Solo gastos']];

  function select(opciones, valor) {
    const s = h('select', {}, opciones.map(([v, t]) => h('option', { value: v }, t)));
    s.value = valor;
    return s;
  }

  async function render(cont) {
    const zonaCategorias = h('div', { class: 'tabla-contenedor' });
    const zonaReglas = h('div', { class: 'tabla-contenedor' });
    const resultadoPrueba = h('span', { class: 'etiqueta gris' }, '—');

    const pruebaConcepto = h('input', { type: 'text', placeholder: 'Ej.: BIZUM DE ANA GARCIA', size: 30 });
    const pruebaTipo = select([['1', 'Ingreso'], ['-1', 'Gasto']], '1');
    const probar = async () => {
      if (!pruebaConcepto.value.trim()) return;
      const r = await intentar(() => api('POST', '/api/reglas/probar',
        { concepto: pruebaConcepto.value, importe_cent: Number(pruebaTipo.value) }));
      if (r) resultadoPrueba.textContent = r.categoria || 'Sin clasificar';
    };
    pruebaConcepto.addEventListener('keydown', e => { if (e.key === 'Enter') probar(); });

    cont.append(
      h('h1', {}, 'Reglas y categorías'),
      h('div', { class: 'tarjeta' },
        h('h2', {}, 'Reglas de clasificación'),
        h('p', { class: 'ayuda' },
          'Cada movimiento importado recibe la categoría de la primera regla que coincide con su concepto ',
          '(las de mayor prioridad se miran antes). No importan las mayúsculas ni las tildes. Si ninguna regla ',
          'coincide, el movimiento queda «Sin clasificar». Los movimientos que cambias a mano no se tocan.'),
        h('div', { class: 'barra-acciones' },
          h('div', { class: 'fila-form' },
            h('div', { class: 'campo' }, h('label', {}, 'Probar un concepto'), pruebaConcepto),
            h('div', { class: 'campo' }, h('label', {}, 'Tipo'), pruebaTipo),
            h('button', { type: 'button', onclick: probar }, 'Probar'),
            h('span', {}, 'Categoría: ', resultadoPrueba)),
          h('button', { type: 'button', class: 'principal', onclick: () => reaplicar(true) }, '↻ Reaplicar reglas')),
        zonaReglas),
      h('div', { class: 'tarjeta' },
        h('h2', {}, 'Categorías'),
        h('p', { class: 'ayuda' }, 'Al borrar una categoría se borran también sus reglas y sus movimientos pasan a «Sin clasificar».'),
        zonaCategorias));

    async function reaplicar(preguntar) {
      if (preguntar && !confirm('¿Volver a clasificar todos los movimientos con las reglas actuales?\n\nLos movimientos que has cambiado a mano no se tocan.')) return;
      const r = await intentar(() => api('POST', '/api/reglas/reaplicar'));
      if (r) aviso(r.cambiados === 1 ? '1 movimiento ha cambiado de categoría' : `${r.cambiados} movimientos han cambiado de categoría`);
    }

    async function preguntarReaplicar() {
      if (confirm('Regla guardada.\n\n¿Quieres aplicar las reglas ahora a los movimientos ya importados?\n(Los cambiados a mano no se tocan.)')) {
        await reaplicar(false);
      }
    }

    async function cargar() {
      const [cats, reglas] = await Promise.all([CountIA.categorias(true), api('GET', '/api/reglas')]);
      pintarReglas(cats, reglas);
      pintarCategorias(cats);
    }

    function pintarReglas(cats, reglas) {
      vaciar(zonaReglas);
      if (!cats.length) {
        zonaReglas.append(h('p', { class: 'vacio' }, 'Crea primero alguna categoría.'));
        return;
      }
      const filaRegla = (r) => {
        const nueva = !r.id;
        const prio = h('input', { type: 'number', value: String(r.prioridad), style: 'width:6rem', 'aria-label': 'Prioridad' });
        const tipo = select(TIPOS, r.tipo);
        tipo.style.minWidth = '9.5rem';
        const patron = h('input', { type: 'text', value: r.patron, size: 24, 'aria-label': 'Patrón', placeholder: 'Texto a buscar', style: 'min-width:10rem' });
        const signo = select(SIGNOS, r.signo);
        signo.style.minWidth = '10.5rem';
        const cat = CountIA.selectCategorias(cats, r.categoria_id);
        cat.style.minWidth = '12rem';
        const activa = h('input', { type: 'checkbox', checked: r.activa, 'aria-label': 'Activa' });
        const datos = () => ({
          tipo: tipo.value, patron: patron.value, signo: signo.value,
          categoria_id: Number(cat.value), prioridad: Number(prio.value) || 0, activa: activa.checked,
        });
        const guardar = h('button', {
          type: 'button', class: nueva ? 'principal' : '',
          onclick: async () => {
            const ok = await intentar(() => nueva
              ? api('POST', '/api/reglas', datos())
              : api('PUT', `/api/reglas/${r.id}`, datos()));
            if (ok === undefined) return;
            await cargar();
            await preguntarReaplicar();
          },
        }, nueva ? '+ Añadir' : 'Guardar');
        const borrar = nueva ? null : h('button', {
          type: 'button', class: 'peligro',
          onclick: async () => {
            if (!confirm(`¿Borrar la regla «${r.patron}»?`)) return;
            if (await intentar(() => api('DELETE', `/api/reglas/${r.id}`)) === undefined) return;
            aviso('Regla borrada');
            cargar();
          },
        }, 'Borrar');
        return h('tr', {},
          h('td', {}, prio), h('td', {}, tipo), h('td', {}, patron), h('td', {}, signo),
          h('td', {}, cat), h('td', {}, activa),
          h('td', { class: 'acciones' }, h('div', { class: 'fila-form' }, guardar, borrar)));
      };

      zonaReglas.append(h('table', { class: 'tabla-edicion' },
        h('thead', {}, h('tr', {},
          h('th', {}, 'Prioridad'), h('th', {}, 'Tipo'), h('th', {}, 'Patrón'), h('th', {}, 'Se aplica a'),
          h('th', {}, 'Categoría'), h('th', {}, 'Activa'), h('th', { class: 'acciones' }, ''))),
        h('tbody', {},
          filaRegla({ id: 0, prioridad: 100, tipo: 'contiene', patron: '', signo: 'ambos', categoria_id: cats[0].id, activa: true }),
          reglas.map(filaRegla))));
    }

    function pintarCategorias(cats) {
      vaciar(zonaCategorias);
      const filaCat = (c) => {
        const nueva = !c.id;
        const color = h('input', { type: 'color', value: c.color, 'aria-label': 'Color' });
        const nombre = h('input', { type: 'text', value: c.nombre, size: 28, 'aria-label': 'Nombre', placeholder: 'Nombre de la categoría' });
        const guardar = h('button', {
          type: 'button', class: nueva ? 'principal' : '',
          onclick: async () => {
            const d = { nombre: nombre.value, color: color.value };
            const ok = await intentar(() => nueva ? api('POST', '/api/categorias', d) : api('PUT', `/api/categorias/${c.id}`, d));
            if (ok === undefined) return;
            aviso(nueva ? 'Categoría creada' : 'Categoría guardada');
            CountIA.invalidarCategorias();
            cargar();
          },
        }, nueva ? '+ Añadir' : 'Guardar');
        const borrar = nueva ? null : h('button', {
          type: 'button', class: 'peligro',
          onclick: async () => {
            const msg = `¿Borrar la categoría «${c.nombre}»?\n\n` +
              `Se borrarán sus ${c.reglas} reglas y sus ${c.movimientos} movimientos pasarán a «Sin clasificar».`;
            if (!confirm(msg)) return;
            if (await intentar(() => api('DELETE', `/api/categorias/${c.id}`)) === undefined) return;
            aviso('Categoría borrada');
            CountIA.invalidarCategorias();
            cargar();
          },
        }, 'Borrar');
        return h('tr', {},
          h('td', {}, color), h('td', {}, nombre),
          h('td', { class: 'num' }, nueva ? '' : String(c.movimientos)),
          h('td', { class: 'num' }, nueva ? '' : String(c.reglas)),
          h('td', { class: 'acciones' }, h('div', { class: 'fila-form' }, guardar, borrar)));
      };
      zonaCategorias.append(h('table', { class: 'tabla-edicion' },
        h('thead', {}, h('tr', {},
          h('th', {}, 'Color'), h('th', {}, 'Nombre'), h('th', { class: 'num' }, 'Movimientos'),
          h('th', { class: 'num' }, 'Reglas'), h('th', { class: 'acciones' }, ''))),
        h('tbody', {}, filaCat({ id: 0, nombre: '', color: '#6b7280' }), cats.map(filaCat))));
    }

    await cargar();
  }

  CountIA.registrarVista('reglas', { titulo: 'Reglas y categorías', render });
})();
