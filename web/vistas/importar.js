/* Vista "Importar extracto": arrastrar y soltar, vista previa, confirmación e historial. */
'use strict';

(() => {
  const { h, vaciar, api, aviso, intentar, euros, claseImporte, fecha } = CountIA;

  async function render(cont) {
    const zonaResultado = h('div');
    const zonaHistorial = h('div', { class: 'tabla-contenedor' });
    const entrada = h('input', { type: 'file', accept: '.csv,.txt,.xls,.xlsx,.ods,.xml', hidden: true });

    const zona = h('div', {
      class: 'zona-soltar', tabindex: '0', role: 'button',
      'aria-label': 'Elegir el fichero del extracto',
      onclick: () => entrada.click(),
      onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); entrada.click(); } },
    },
    h('span', { class: 'grande' }, '📄 Arrastra aquí el extracto del banco'),
    h('span', {}, 'o pulsa para buscarlo en el ordenador (Excel, CSV o XML)'));

    zona.addEventListener('dragover', e => { e.preventDefault(); zona.classList.add('encima'); });
    zona.addEventListener('dragleave', () => zona.classList.remove('encima'));
    zona.addEventListener('drop', e => {
      e.preventDefault();
      zona.classList.remove('encima');
      if (e.dataTransfer.files.length) analizar(e.dataTransfer.files[0]);
    });
    entrada.addEventListener('change', () => {
      if (entrada.files.length) analizar(entrada.files[0]);
      entrada.value = '';
    });

    cont.append(
      h('h1', {}, 'Importar extracto'),
      h('div', { class: 'tarjeta' },
        h('p', { class: 'ayuda' },
          'Descarga el extracto desde la web de tu banco y arrástralo aquí. Antes de guardar nada verás ',
          'una vista previa. Puedes importar el mismo extracto varias veces o extractos que se solapan: ',
          'los movimientos repetidos se detectan y no se duplican.'),
        zona, entrada),
      zonaResultado,
      h('div', { class: 'tarjeta' }, h('h2', {}, 'Importaciones anteriores'), zonaHistorial));

    async function analizar(fichero) {
      vaciar(zonaResultado).append(h('div', { class: 'tarjeta' }, `Analizando «${fichero.name}»…`));
      const fd = new FormData();
      fd.append('fichero', fichero, fichero.name);
      try {
        const vp = await api('POST', '/api/importar/previsualizar', fd);
        pintarVistaPrevia(vp);
      } catch (e) {
        vaciar(zonaResultado).append(h('div', { class: 'aviso-error tarjeta' },
          h('strong', {}, 'No se ha podido leer el fichero. '), e.message));
      }
    }

    function pintarVistaPrevia(vp) {
      const btnConfirmar = h('button', { type: 'button', class: 'principal grande' },
        vp.nuevos > 0 ? `✔ Guardar ${vp.nuevos} movimientos nuevos` : '✔ Registrar la importación');
      const btnCancelar = h('button', {
        type: 'button', class: 'grande', onclick: () => {
          vaciar(zonaResultado);
          // Para que al cerrar la ventana no se pregunte por una importación ya cancelada.
          api('DELETE', `/api/importar/pendiente/${encodeURIComponent(vp.token)}`).catch(() => {});
        },
      }, 'Cancelar');

      btnConfirmar.addEventListener('click', async () => {
        btnConfirmar.disabled = true;
        btnCancelar.disabled = true;
        try {
          const r = await api('POST', '/api/importar/confirmar', { token: vp.token });
          pintarResultado(r, vp.fichero);
          cargarHistorial();
        } catch (e) {
          aviso(e.message, 'error');
          btnConfirmar.disabled = false;
          btnCancelar.disabled = false;
        }
      });

      vaciar(zonaResultado).append(h('div', { class: 'tarjeta' },
        h('h2', {}, `Vista previa de «${vp.fichero}»`),
        h('p', { class: 'ayuda' },
          [`Formato ${vp.formato.toUpperCase()}`, vp.codificacion && `codificación ${vp.codificacion}`, `perfil «${vp.perfil}»`]
            .filter(Boolean).join(' · ')),
        h('div', { class: 'cifras' },
          cifra('Movimientos nuevos', vp.nuevos, 'ingreso'),
          cifra('Ya importados (se ignorarán)', vp.duplicados, ''),
          cifra('Filas con errores', vp.total_errores, vp.total_errores ? 'gasto' : ''),
          cifra('Filas que no son movimientos', vp.ignoradas, '')),
        vp.total_errores ? tablaErrores(vp.errores, vp.total_errores) : null,
        h('h2', {}, vp.movimientos > vp.filas.length
          ? `Primeros ${vp.filas.length} de ${vp.movimientos} movimientos`
          : `${vp.movimientos} movimientos`),
        h('div', { class: 'tabla-contenedor' }, h('table', {},
          h('thead', {}, h('tr', {},
            h('th', {}, 'Fila'), h('th', {}, 'Fecha'), h('th', {}, 'Concepto'),
            h('th', { class: 'num' }, 'Importe'), h('th', { class: 'num' }, 'Saldo'),
            h('th', {}, 'Categoría prevista'), h('th', {}, 'Estado'))),
          h('tbody', {}, vp.filas.map(f => h('tr', { class: f.duplicado ? 'duplicado' : '' },
            h('td', {}, f.fila),
            h('td', { class: 'fecha' }, fecha(f.fecha)),
            h('td', { class: 'concepto' }, f.concepto),
            h('td', { class: 'num ' + claseImporte(f.importe_cent) }, euros(f.importe_cent)),
            h('td', { class: 'num' }, euros(f.saldo_cent)),
            h('td', {}, f.categoria || h('span', { class: 'etiqueta gris' }, 'Sin clasificar')),
            h('td', {}, f.duplicado
              ? h('span', { class: 'etiqueta gris' }, 'Ya importado')
              : h('span', { class: 'etiqueta' }, 'Nuevo'))))))),
        h('div', { class: 'barra-acciones' }, h('div', { class: 'fila-form' }, btnConfirmar, btnCancelar))));
      btnConfirmar.focus();
    }

    function pintarResultado(r, nombre) {
      const hayErrores = r.errores.length > 0;
      vaciar(zonaResultado).append(h('div', { class: 'tarjeta resultado' + (hayErrores ? ' con-errores' : '') },
        h('h2', {}, `✔ Importación de «${nombre}» completada`),
        h('ul', {},
          h('li', {}, h('strong', {}, r.nuevos), ' movimientos nuevos guardados'),
          h('li', {}, h('strong', {}, r.duplicados), ' duplicados ignorados (ya estaban importados)'),
          h('li', {}, h('strong', {}, r.errores.length), ' filas con error')),
        hayErrores ? tablaErrores(r.errores, r.errores.length) : null,
        h('a', { class: 'boton principal', href: '#movimientos' }, 'Ver los movimientos')));
      aviso(`${r.nuevos} movimientos nuevos guardados`);
    }

    async function cargarHistorial() {
      const lista = await intentar(() => api('GET', '/api/importaciones'));
      if (!lista) return;
      vaciar(zonaHistorial);
      if (!lista.length) {
        zonaHistorial.append(h('p', { class: 'vacio' }, 'Todavía no se ha importado ningún extracto.'));
        return;
      }
      zonaHistorial.append(h('table', {},
        h('thead', {}, h('tr', {},
          h('th', {}, 'Fecha'), h('th', {}, 'Fichero'), h('th', {}, 'Formato'),
          h('th', { class: 'num' }, 'Nuevos'), h('th', { class: 'num' }, 'Duplicados'),
          h('th', { class: 'num' }, 'Errores'))),
        h('tbody', {}, lista.map(filaHistorial))));
    }

    function filaHistorial(i) {
      const celdaErr = h('td', { class: 'num' }, String(i.errores));
      const tr = h('tr', {},
        h('td', { class: 'fecha' }, fecha(i.fecha) + ' ' + i.fecha.slice(11, 16)),
        h('td', {}, i.fichero),
        h('td', {}, i.formato.toUpperCase()),
        h('td', { class: 'num' }, String(i.nuevos)),
        h('td', { class: 'num' }, String(i.duplicados)),
        celdaErr);
      if (i.errores > 0) {
        // Botón que muestra u oculta los errores; se piden al servidor solo la primera vez.
        let detalle = null;
        const textoVer = `Ver ${i.errores}`;
        const boton = h('button', {
          type: 'button', class: 'pequeno', 'aria-expanded': 'false',
          onclick: async () => {
            if (!detalle) {
              boton.disabled = true;
              const errs = await intentar(() => api('GET', `/api/importaciones/${i.id}/errores`));
              boton.disabled = false;
              if (!errs) return;
              detalle = h('tr', { hidden: true }, h('td', { colspan: '6' }, tablaErrores(errs, errs.length)));
              tr.after(detalle);
            }
            detalle.hidden = !detalle.hidden;
            boton.textContent = detalle.hidden ? textoVer : 'Ocultar';
            boton.setAttribute('aria-expanded', String(!detalle.hidden));
          },
        }, textoVer);
        vaciar(celdaErr).append(boton);
      }
      return tr;
    }

    cargarHistorial();
  }

  function tablaErrores(errores, total) {
    return h('div', { class: 'aviso-error', style: 'margin-bottom:1rem' },
      h('strong', {}, total === 1 ? 'Esta fila no se ha podido leer:' : `Estas ${total} filas no se han podido leer:`),
      h('div', { class: 'tabla-contenedor' }, h('table', {},
        h('thead', {}, h('tr', {}, h('th', {}, 'Fila'), h('th', {}, 'Motivo'), h('th', {}, 'Contenido'))),
        h('tbody', {}, errores.map(e => h('tr', {},
          h('td', {}, e.fila), h('td', {}, e.motivo), h('td', {}, h('code', {}, e.contenido))))))),
      total > errores.length ? h('p', {}, `… y ${total - errores.length} más.`) : null);
  }

  function cifra(titulo, valor, clase) {
    return h('div', { class: 'cifra' },
      h('div', { class: 'titulo' }, titulo),
      h('div', { class: 'valor ' + clase }, String(valor)));
  }

  CountIA.registrarVista('importar', { titulo: 'Importar extracto', render });
})();
