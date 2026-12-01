/* Vista "Plantillas de factura": crear desde Excel/LibreOffice, editar el HTML con vista previa
 * y lista de marcadores. Rutas: #plantillas, #plantillas?id=N (editar), #plantillas?nueva=1. */
'use strict';

(() => {
  const { h, vaciar, api, aviso, intentar } = CountIA;

  /** Plantilla convertida pendiente de revisar (se pasa del listado al editor). */
  let convertida = null;

  const PLANTILLA_VACIA = `<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Factura {{numero}}</title>
<style>
  body { font-family: Arial, sans-serif; font-size: 11pt; }
  table { width: 100%; border-collapse: collapse; }
  td, th { padding: 4pt; border-bottom: 1px solid #ccc; text-align: left; }
</style>
</head>
<body>
<h1>Factura {{numero}}</h1>
<p>Fecha: {{fecha}}</p>
<p><strong>{{emisor_nombre}}</strong> · {{emisor_nif}}<br>{{emisor_direccion}}</p>
<p>Cliente: <strong>{{cliente_nombre}}</strong> · {{cliente_nif}}<br>{{cliente_direccion}}</p>
<table>
  <tr><th>Concepto</th><th>Cantidad</th><th>Precio</th><th>Importe</th></tr>
  {{#lineas}}
  <tr><td>{{linea.concepto}}</td><td>{{linea.cantidad}}</td><td>{{linea.precio}}</td><td>{{linea.importe}}</td></tr>
  {{/lineas}}
</table>
<p>Base: {{base}} · IVA: {{iva}} · <strong>Total: {{total}}</strong></p>
</body>
</html>
`;

  function parametros() {
    return new URLSearchParams(location.hash.split('?')[1] || '');
  }

  function listaAvisos(avisos) {
    if (!avisos || !avisos.length) return null;
    return h('div', { class: 'aviso-error', style: 'background:var(--aviso-fondo);color:var(--aviso)' },
      h('strong', {}, 'Conviene revisar:'), h('ul', {}, avisos.map(a => h('li', {}, a))));
  }

  function descargar(nombre, html) {
    const enlace = h('a', { href: URL.createObjectURL(new Blob([html], { type: 'text/html' })), download: `${nombre}.html` });
    document.body.append(enlace);
    enlace.click();
    setTimeout(() => { URL.revokeObjectURL(enlace.href); enlace.remove(); }, 1000);
  }

  async function render(cont) {
    const p = parametros();
    if (p.has('id') || p.has('nueva')) return renderEditor(cont, p);
    return renderListado(cont);
  }

  // --- Listado y conversión -----------------------------------------------------------------

  async function renderListado(cont) {
    const zonaLista = h('div', { class: 'tabla-contenedor' });
    const zonaResultado = h('div');
    const entrada = h('input', { type: 'file', accept: '.xlsx,.xls,.ods,.odt,.html,.htm', hidden: true });
    const zona = h('div', {
      class: 'zona-soltar', tabindex: '0', role: 'button',
      'aria-label': 'Elegir el documento con el diseño de la factura',
      onclick: () => entrada.click(),
      onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); entrada.click(); } },
    },
    h('span', { class: 'grande' }, '📄 Arrastra aquí tu factura de Excel o de LibreOffice'),
    h('span', {}, 'o pulsa para buscarla (.xlsx, .xls, .ods, .odt o .html)'));
    zona.addEventListener('dragover', e => { e.preventDefault(); zona.classList.add('encima'); });
    zona.addEventListener('dragleave', () => zona.classList.remove('encima'));
    zona.addEventListener('drop', e => {
      e.preventDefault();
      zona.classList.remove('encima');
      if (e.dataTransfer.files.length) convertir(e.dataTransfer.files[0]);
    });
    entrada.addEventListener('change', () => {
      if (entrada.files.length) convertir(entrada.files[0]);
      entrada.value = '';
    });

    cont.append(
      h('div', { class: 'barra-acciones' },
        h('h1', {}, 'Plantillas de factura'),
        h('a', { class: 'boton', href: '#plantillas?nueva=1' }, '+ Plantilla en blanco')),
      h('div', { class: 'tarjeta' },
        h('h2', {}, 'Crear una plantilla desde Excel o LibreOffice'),
        h('p', { class: 'ayuda' },
          'Diseña la factura como siempre (logotipo, colores, tablas) y escribe, donde vaya cada dato, un ',
          'marcador entre dobles llaves: ', h('code', {}, '{{cliente_nombre}}'), ', ', h('code', {}, '{{fecha}}'), ', ',
          h('code', {}, '{{total}}'), '… En la fila de la tabla de conceptos escribe ', h('code', {}, '{{linea.concepto}}'), ', ',
          h('code', {}, '{{linea.cantidad}}'), ', ', h('code', {}, '{{linea.importe}}'),
          ': esa fila se repetirá por cada línea de la factura. Abajo tienes la lista completa de marcadores.'),
        zona, entrada),
      zonaResultado,
      h('div', { class: 'tarjeta' }, h('h2', {}, 'Mis plantillas'), zonaLista),
      await tarjetaMarcadores());

    async function convertir(fichero) {
      vaciar(zonaResultado).append(h('div', { class: 'tarjeta' }, `Convirtiendo «${fichero.name}»…`));
      const fd = new FormData();
      fd.append('fichero', fichero, fichero.name);
      try {
        convertida = await api('POST', '/api/plantillas/convertir', fd);
        vaciar(zonaResultado);
        location.hash = '#plantillas?nueva=1&convertida=1';
      } catch (e) {
        vaciar(zonaResultado).append(h('div', { class: 'aviso-error tarjeta' },
          h('strong', {}, 'No se ha podido convertir el documento. '), e.message));
      }
    }

    const lista = await api('GET', '/api/plantillas');
    if (!lista.length) {
      zonaLista.append(h('p', { class: 'vacio' }, 'No hay ninguna plantilla. Crea una desde un documento o en blanco.'));
      return;
    }
    zonaLista.append(h('table', {},
      h('thead', {}, h('tr', {},
        h('th', {}, 'Nombre'), h('th', { class: 'num' }, 'Facturas que la usan'), h('th', {}, 'Último cambio'), h('th', {}, ''))),
      h('tbody', {}, lista.map(pl => h('tr', {},
        h('td', {}, h('a', { href: `#plantillas?id=${pl.id}` }, pl.nombre)),
        h('td', { class: 'num' }, String(pl.facturas)),
        h('td', {}, CountIA.fecha(pl.actualizada_en) + ' ' + pl.actualizada_en.slice(11, 16)),
        h('td', {}, h('div', { class: 'fila-form' },
          h('a', { class: 'boton pequeno', href: `#plantillas?id=${pl.id}` }, 'Editar'),
          h('button', {
            type: 'button', class: 'pequeno',
            onclick: async () => {
              const d = await intentar(() => api('GET', `/api/plantillas/${pl.id}`));
              if (d) descargar(d.nombre, d.html);
            },
          }, 'Descargar'),
          h('button', {
            type: 'button', class: 'pequeno peligro',
            onclick: async () => {
              const msg = `¿Borrar la plantilla «${pl.nombre}»?` + (pl.facturas
                ? `\n\n${pl.facturas} facturas la usan; pasarán a mostrarse con la primera plantilla que quede.` : '');
              if (!confirm(msg)) return;
              if (await intentar(() => api('DELETE', `/api/plantillas/${pl.id}`)) === undefined) return;
              aviso('Plantilla borrada');
              CountIA.navegar();
            },
          }, 'Borrar'))))))));
  }

  async function tarjetaMarcadores(alElegir) {
    const marcadores = await api('GET', '/api/plantillas/marcadores');
    return h('details', { class: 'tarjeta' },
      h('summary', {}, h('strong', {}, 'Marcadores disponibles')),
      h('p', { class: 'ayuda' }, alElegir
        ? 'Pulsa un marcador para insertarlo donde está el cursor en el editor.'
        : 'Escríbelos tal cual, con las dobles llaves.'),
      h('div', { class: 'tabla-contenedor' }, h('table', {},
        h('tbody', {}, marcadores.map(m => {
          const esBloque = m.descripcion.startsWith('Bloque');
          const texto = esBloque ? `{{#${m.nombre}}} … {{/${m.nombre}}}` : `{{${m.nombre}}}`;
          return h('tr', {},
            h('td', {}, alElegir
              ? h('button', { type: 'button', class: 'pequeno', onclick: () => alElegir(m.nombre, esBloque) }, h('code', {}, texto))
              : h('code', {}, texto)),
            h('td', {}, m.descripcion));
        })))));
  }

  // --- Editor -------------------------------------------------------------------------------

  async function renderEditor(cont, p) {
    const id = p.has('id') ? Number(p.get('id')) : null;
    let datos;
    let avisosIniciales = [];
    let origen = null;
    if (id) {
      datos = await api('GET', `/api/plantillas/${id}`);
    } else if (p.has('convertida') && convertida) {
      datos = { nombre: convertida.nombre, html: convertida.html };
      avisosIniciales = convertida.avisos;
      origen = convertida.origen;
      convertida = null;
    } else {
      datos = { nombre: '', html: PLANTILLA_VACIA };
    }

    const nombre = h('input', { type: 'text', value: datos.nombre, placeholder: 'Nombre de la plantilla', size: 30 });
    const editor = h('textarea', { spellcheck: false, 'aria-label': 'HTML de la plantilla', rows: 28 }, datos.html);
    editor.style.width = '100%';
    editor.style.boxSizing = 'border-box';
    editor.style.minHeight = '32rem';
    const marco = h('iframe', {
      title: 'Vista previa con una factura de ejemplo', sandbox: '',
      style: 'width:100%;height:42rem;border:1px solid var(--borde);border-radius:8px;background:#fff',
    });
    const zonaAvisos = h('div');
    const zonaError = h('div');

    let temporizador = null;
    async function previsualizar() {
      try {
        const r = await api('POST', '/api/plantillas/vista-previa', { html: editor.value });
        marco.srcdoc = r.html;
        vaciar(zonaError);
        vaciar(zonaAvisos);
        if (r.avisos.length) zonaAvisos.append(listaAvisos(r.avisos));
      } catch (e) {
        vaciar(zonaError).append(h('div', { class: 'aviso-error' }, e.message));
      }
    }
    editor.addEventListener('input', () => { clearTimeout(temporizador); temporizador = setTimeout(previsualizar, 600); });

    function insertar(marcador, esBloque) {
      const texto = esBloque ? `{{#${marcador}}}\n\n{{/${marcador}}}` : `{{${marcador}}}`;
      const [a, b] = [editor.selectionStart, editor.selectionEnd];
      editor.setRangeText(texto, a, b, 'end');
      editor.focus();
      previsualizar();
    }

    const guardar = h('button', { type: 'button', class: 'principal grande' }, '✔ Guardar plantilla');
    guardar.addEventListener('click', async () => {
      const cuerpo = { nombre: nombre.value, html: editor.value };
      guardar.disabled = true;
      try {
        if (id) {
          await api('PUT', `/api/plantillas/${id}`, cuerpo);
          aviso('Plantilla guardada');
        } else {
          const r = await api('POST', '/api/plantillas', cuerpo);
          aviso('Plantilla creada');
          location.hash = `#plantillas?id=${r.id}`;
          return;
        }
      } catch (e) {
        aviso(e.message, 'error');
      }
      guardar.disabled = false;
    });

    const tituloOrigen = { excel: 'la hoja de cálculo', odt: 'el documento de LibreOffice', html: 'la página HTML' }[origen];
    cont.append(...[
      h('div', { class: 'barra-acciones' },
        h('h1', {}, id ? `Plantilla «${datos.nombre}»` : 'Nueva plantilla'),
        h('a', { class: 'boton', href: '#plantillas' }, '← Volver a las plantillas')),
      tituloOrigen ? h('div', { class: 'tarjeta resultado' },
        h('strong', {}, `✔ Plantilla creada a partir de ${tituloOrigen}. `),
        'Revisa la vista previa (sale con datos de ejemplo), corrige lo que haga falta y pulsa «Guardar plantilla».',
        listaAvisos(avisosIniciales)) : null,
      h('div', { class: 'tarjeta' },
        h('div', { class: 'barra-acciones' },
          h('div', { class: 'fila-form' }, h('div', { class: 'campo' }, h('label', {}, 'Nombre'), nombre)),
          h('div', { class: 'fila-form' },
            h('button', { type: 'button', onclick: () => descargar(nombre.value || 'plantilla', editor.value) }, 'Descargar HTML'),
            guardar)),
        zonaError),
      h('div', { class: 'rejilla-2' },
        h('div', { class: 'tarjeta' },
          h('h2', {}, 'HTML'),
          h('p', { class: 'ayuda' }, 'Los cambios se ven a la derecha al dejar de escribir.'),
          editor),
        h('div', { class: 'tarjeta' },
          h('h2', {}, 'Vista previa'),
          zonaAvisos,
          marco)),
      await tarjetaMarcadores(insertar),
    ].filter(Boolean));
    previsualizar();
  }

  CountIA.registrarVista('plantillas', { titulo: 'Plantillas de factura', render });
})();
