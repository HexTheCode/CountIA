/* Vista "Facturas": datos del emisor, listado, alta/edición con líneas y totales, e impresión.
 * Rutas: #facturas (listado), #facturas?nueva=1, #facturas?id=N (editar), #facturas?copiar=N. */
'use strict';

(() => {
  const { h, vaciar, api, aviso, intentar, euros, fecha, iso } = CountIA;

  const TIPOS_IVA = [21, 10, 4, 0];
  const TIPOS_IRPF = [0, 7, 15, 19];

  /** "1.234,5" → 123450 (centésimas, sin coma flotante). null si no es un número válido. */
  function aCentesimas(texto) {
    let s = String(texto).replace(/[\s€]/g, '');
    if (!s) return null;
    if (s.includes(',')) s = s.replace(/\./g, '').replace(',', '.');
    const m = /^(-?)(\d+)(?:\.(\d{1,2}))?$/.exec(s);
    if (!m) return null;
    const n = Number(m[2]) * 100 + Number((m[3] || '').padEnd(2, '0'));
    return m[1] ? -n : n;
  }

  /** 150 → "1,5"; con `dosDecimales` 4550 → "45,50". */
  function textoDecimal(n, dosDecimales) {
    const signo = n < 0 ? '-' : '';
    const abs = Math.abs(n);
    let dec = String(abs % 100).padStart(2, '0');
    if (!dosDecimales) dec = dec.replace(/0+$/, '');
    return `${signo}${Math.floor(abs / 100)}${dec ? ',' + dec : ''}`;
  }

  function parametros() {
    return new URLSearchParams(location.hash.split('?')[1] || '');
  }

  function select(opciones, valor) {
    const s = h('select', {}, opciones.map(([v, t]) => h('option', { value: String(v) }, t)));
    s.value = String(valor);
    return s;
  }

  function campo(etiqueta, control, ancho) {
    return h('div', { class: 'campo', style: ancho ? `flex:1 1 ${ancho}` : null }, h('label', {}, etiqueta), control);
  }

  function abrirFactura(id) {
    window.open(`/api/facturas/${id}/html?imprimir=1`, '_blank', 'noopener');
  }

  async function render(cont) {
    const p = parametros();
    if (p.has('id') || p.has('nueva') || p.has('copiar')) return renderFormulario(cont, p);
    return renderListado(cont);
  }

  // --- Listado ------------------------------------------------------------------------------

  async function renderListado(cont) {
    const emisor = await api('GET', '/api/emisor');
    const zonaLista = h('div', { class: 'tabla-contenedor' });
    const anio = h('select', { 'aria-label': 'Año' }, h('option', { value: '' }, 'Todos los años'));

    cont.append(
      h('div', { class: 'barra-acciones' },
        h('h1', {}, 'Facturas'),
        h('a', { class: 'boton principal grande', href: '#facturas?nueva=1' }, '+ Nueva factura')),
      tarjetaEmisor(emisor),
      h('div', { class: 'tarjeta' },
        h('div', { class: 'barra-acciones' }, h('h2', {}, 'Facturas emitidas'), anio),
        zonaLista));

    let todas = await api('GET', '/api/facturas');
    const anios = [...new Set(todas.map(f => f.fecha.slice(0, 4)))];
    anios.forEach(a => anio.append(h('option', { value: a }, a)));
    anio.addEventListener('change', pintar);
    pintar();

    function pintar() {
      const lista = anio.value ? todas.filter(f => f.fecha.startsWith(anio.value)) : todas;
      vaciar(zonaLista);
      if (!lista.length) {
        zonaLista.append(h('p', { class: 'vacio' },
          'Todavía no hay facturas. Pulsa «+ Nueva factura» para crear la primera.'));
        return;
      }
      const base = lista.reduce((s, f) => s + f.base_cent, 0);
      const total = lista.reduce((s, f) => s + f.total_cent, 0);
      zonaLista.append(h('table', {},
        h('thead', {}, h('tr', {},
          h('th', {}, 'Número'), h('th', {}, 'Fecha'), h('th', {}, 'Cliente'),
          h('th', { class: 'num' }, 'Base'), h('th', { class: 'num' }, 'Total'), h('th', {}, ''))),
        h('tbody', {}, lista.map(f => h('tr', {},
          h('td', {}, h('a', { href: `#facturas?id=${f.id}` }, f.numero)),
          h('td', {}, fecha(f.fecha)),
          h('td', {}, f.cliente_nombre),
          h('td', { class: 'num' }, euros(f.base_cent)),
          h('td', { class: 'num' }, h('strong', {}, euros(f.total_cent))),
          h('td', {}, h('div', { class: 'fila-form' },
            h('button', { type: 'button', class: 'pequeno', onclick: () => abrirFactura(f.id) }, '🖨 Ver e imprimir'),
            h('a', { class: 'boton pequeno', href: `#facturas?id=${f.id}` }, 'Editar'),
            h('a', { class: 'boton pequeno', href: `#facturas?copiar=${f.id}` }, 'Duplicar'),
            h('button', {
              type: 'button', class: 'pequeno peligro',
              onclick: async () => {
                const msg = `¿Borrar la factura ${f.numero}?\n\nSi ya la has entregado al cliente, lo correcto ` +
                  'es no borrarla y hacer una factura rectificativa (con importes en negativo).';
                if (!confirm(msg)) return;
                if (await intentar(() => api('DELETE', `/api/facturas/${f.id}`)) === undefined) return;
                aviso(`Factura ${f.numero} borrada`);
                todas = todas.filter(x => x.id !== f.id);
                pintar();
              },
            }, 'Borrar')))))),
        h('tfoot', {}, h('tr', {},
          h('th', { colspan: 3 }, `${lista.length} facturas`),
          h('th', { class: 'num' }, euros(base)),
          h('th', { class: 'num' }, euros(total)),
          h('th', {}, '')))));
    }
  }

  function tarjetaEmisor(e) {
    const c = {
      nombre: h('input', { type: 'text', value: e.nombre, placeholder: 'Nombre o razón social' }),
      nif: h('input', { type: 'text', value: e.nif, size: 12 }),
      direccion: h('textarea', { rows: 3, placeholder: 'Calle, número\nCódigo postal y localidad' }, e.direccion),
      email: h('input', { type: 'text', value: e.email }),
      telefono: h('input', { type: 'text', value: e.telefono, size: 14 }),
      iban: h('input', { type: 'text', value: e.iban, size: 30 }),
      serie: h('input', { type: 'text', value: e.serie, size: 6 }),
    };
    c.direccion.style.width = '100%';
    const guardar = async () => {
      const datos = Object.fromEntries(Object.entries(c).map(([k, el]) => [k, el.value]));
      if (await intentar(() => api('PUT', '/api/emisor', datos)) === undefined) return;
      aviso('Datos guardados');
    };
    return h('details', { class: 'tarjeta', open: !e.nombre },
      h('summary', {}, h('strong', {}, 'Mis datos para las facturas'),
        e.nombre ? ` — ${e.nombre}` : ' (rellénalos antes de la primera factura)'),
      h('p', { class: 'ayuda' },
        'Aparecen en todas las facturas. Si los cambias, las facturas ya hechas conservan los datos de ',
        'cuando se guardaron. La serie va delante del número (F2026-0001); cada serie y año se numera desde 1.'),
      h('div', { class: 'fila-form' },
        campo('Nombre', c.nombre, '18rem'), campo('NIF / CIF', c.nif), campo('Serie', c.serie)),
      h('div', { class: 'fila-form', style: 'margin-top:.75rem' }, campo('Dirección', c.direccion, '20rem')),
      h('div', { class: 'fila-form', style: 'margin-top:.75rem' },
        campo('Correo', c.email, '14rem'), campo('Teléfono', c.telefono), campo('IBAN (para el pago)', c.iban, '18rem'),
        h('button', { type: 'button', class: 'principal', onclick: guardar }, 'Guardar mis datos')));
  }

  // --- Formulario ---------------------------------------------------------------------------

  async function renderFormulario(cont, p) {
    const id = p.has('id') ? Number(p.get('id')) : null;
    const origen = id || (p.has('copiar') ? Number(p.get('copiar')) : null);
    const [plantillas, emisor, f] = await Promise.all([
      api('GET', '/api/plantillas'),
      api('GET', '/api/emisor'),
      origen ? api('GET', `/api/facturas/${origen}`) : null,
    ]);
    const hoy = iso(new Date());
    const datos = f || {
      fecha: hoy, vencimiento: '', serie: '', plantilla_id: plantillas[0] ? plantillas[0].id : null,
      cliente_nombre: '', cliente_nif: '', cliente_direccion: '', cliente_email: '', irpf_pct: 0, notas: '',
      lineas: [{ concepto: '', cantidad: 100, precio_cent: 0, iva_pct: 21 }],
    };
    if (!id && f) { datos.fecha = hoy; datos.vencimiento = ''; }

    const c = {
      fecha: h('input', { type: 'date', value: datos.fecha }),
      vencimiento: h('input', { type: 'date', value: datos.vencimiento || '' }),
      serie: h('input', { type: 'text', value: id ? datos.serie : '', placeholder: emisor.serie, size: 6 }),
      plantilla: select(plantillas.map(x => [x.id, x.nombre]), datos.plantilla_id || (plantillas[0] && plantillas[0].id) || ''),
      cliente_nombre: h('input', { type: 'text', value: datos.cliente_nombre, placeholder: 'Nombre y apellidos o empresa' }),
      cliente_nif: h('input', { type: 'text', value: datos.cliente_nif, size: 12 }),
      cliente_direccion: h('textarea', { rows: 2 }, datos.cliente_direccion),
      cliente_email: h('input', { type: 'text', value: datos.cliente_email }),
      irpf: select(TIPOS_IRPF.map(t => [t, t ? `${t} %` : 'Sin retención']), datos.irpf_pct),
      notas: h('textarea', { rows: 2, placeholder: 'Forma de pago, observaciones… (opcional)' }, datos.notas),
    };
    c.cliente_direccion.style.width = '100%';
    c.notas.style.width = '100%';
    if (!TIPOS_IRPF.includes(datos.irpf_pct)) c.irpf.append(h('option', { value: String(datos.irpf_pct) }, `${datos.irpf_pct} %`));
    c.irpf.value = String(datos.irpf_pct);

    const numero = h('strong', {}, id ? datos.numero : '…');
    const cuerpoLineas = h('tbody');
    const zonaTotales = h('div', { class: 'cifras' });
    const filas = [];

    function filaLinea(l) {
      const concepto = h('input', { type: 'text', value: l.concepto, placeholder: 'Concepto', 'aria-label': 'Concepto' });
      const cantidad = h('input', { type: 'text', value: textoDecimal(l.cantidad), size: 6, 'aria-label': 'Cantidad', inputmode: 'decimal' });
      const precio = h('input', { type: 'text', value: textoDecimal(l.precio_cent, true), size: 9, 'aria-label': 'Precio', inputmode: 'decimal' });
      const iva = select(TIPOS_IVA.map(t => [t, `${t} %`]), l.iva_pct);
      if (!TIPOS_IVA.includes(l.iva_pct)) { iva.append(h('option', { value: String(l.iva_pct) }, `${l.iva_pct} %`)); iva.value = String(l.iva_pct); }
      const importe = h('td', { class: 'num' }, '');
      const fila = { concepto, cantidad, precio, iva, importe };
      const quitar = h('button', {
        type: 'button', class: 'peligro pequeno', title: 'Quitar la línea',
        onclick: () => {
          if (filas.length === 1) return;
          filas.splice(filas.indexOf(fila), 1);
          tr.remove();
          recalcular();
        },
      }, '✕');
      const tr = h('tr', {}, h('td', {}, concepto), h('td', {}, cantidad), h('td', {}, precio), h('td', {}, iva), importe,
        h('td', { class: 'acciones' }, quitar));
      [concepto, cantidad, precio].forEach(el => el.addEventListener('input', recalcularPronto));
      iva.addEventListener('change', recalcular);
      filas.push(fila);
      cuerpoLineas.append(tr);
      return fila;
    }

    /** Líneas del formulario; si hay algún número mal escrito, lo marca y devuelve null. */
    function leerLineas(marcar) {
      let ok = true;
      const lineas = filas.map(f => {
        const cantidad = aCentesimas(f.cantidad.value);
        const precio = aCentesimas(f.precio.value);
        f.cantidad.setCustomValidity(cantidad === null ? 'Cantidad no válida' : '');
        f.precio.setCustomValidity(precio === null ? 'Precio no válido' : '');
        if (cantidad === null || precio === null) ok = false;
        return { concepto: f.concepto.value, cantidad: cantidad || 0, precio_cent: precio || 0, iva_pct: Number(f.iva.value) };
      });
      if (!ok && marcar) filas.forEach(f => { f.cantidad.reportValidity(); f.precio.reportValidity(); });
      return ok ? lineas : null;
    }

    let temporizador = null;
    function recalcularPronto() { clearTimeout(temporizador); temporizador = setTimeout(recalcular, 250); }

    async function recalcular() {
      const lineas = leerLineas(false);
      if (!lineas) return;
      let t;
      try { t = await api('POST', '/api/facturas/calcular', { lineas, irpf_pct: Number(c.irpf.value) }); } catch (e) { return; }
      filas.forEach((f, i) => { f.importe.textContent = euros(t.lineas_cent[i]); });
      const cifra = (titulo, valor, clase) => h('div', { class: 'cifra' },
        h('div', { class: 'titulo' }, titulo), h('div', { class: 'valor ' + (clase || '') }, valor));
      vaciar(zonaTotales).append(...[
        cifra('Base imponible', euros(t.base_cent)),
        ...t.desglose_iva.filter(d => d.iva_pct > 0).map(d => cifra(`IVA ${d.iva_pct} %`, euros(d.cuota_cent))),
        t.irpf_cent ? cifra(`Retención IRPF ${c.irpf.value} %`, '−' + euros(t.irpf_cent)) : null,
        cifra('Total', euros(t.total_cent), 'ingreso'),
      ].filter(Boolean));
    }

    async function actualizarNumero() {
      if (id || !c.fecha.value) return;
      const q = CountIA.query({ fecha: c.fecha.value, serie: c.serie.value });
      try { numero.textContent = (await api('GET', `/api/facturas/siguiente-numero?${q}`)).numero; } catch (e) { numero.textContent = '—'; }
    }

    datos.lineas.forEach(filaLinea);
    c.irpf.addEventListener('change', recalcular);
    c.fecha.addEventListener('change', actualizarNumero);
    c.serie.addEventListener('change', actualizarNumero);

    const guardar = h('button', { type: 'button', class: 'principal grande' }, id ? '✔ Guardar cambios' : '✔ Guardar factura');
    guardar.addEventListener('click', async () => {
      const lineas = leerLineas(true);
      if (!lineas) return;
      const cuerpo = {
        fecha: c.fecha.value, vencimiento: c.vencimiento.value || null, serie: c.serie.value || null,
        plantilla_id: c.plantilla.value ? Number(c.plantilla.value) : null,
        cliente_nombre: c.cliente_nombre.value, cliente_nif: c.cliente_nif.value,
        cliente_direccion: c.cliente_direccion.value, cliente_email: c.cliente_email.value,
        irpf_pct: Number(c.irpf.value), notas: c.notas.value, lineas,
      };
      guardar.disabled = true;
      try {
        if (id) {
          await api('PUT', `/api/facturas/${id}`, cuerpo);
          aviso('Factura guardada');
          CountIA.navegar();
        } else {
          const r = await api('POST', '/api/facturas', cuerpo);
          aviso(`Factura ${r.numero} guardada`);
          location.hash = `#facturas?id=${r.id}`;
        }
      } catch (e) {
        aviso(e.message, 'error');
        guardar.disabled = false;
      }
    });

    cont.append(...[
      h('div', { class: 'barra-acciones' },
        h('h1', {}, id ? `Factura ${datos.numero}` : 'Nueva factura'),
        h('div', { class: 'fila-form' },
          id ? h('button', { type: 'button', onclick: () => abrirFactura(id) }, '🖨 Ver e imprimir') : null,
          h('a', { class: 'boton', href: '#facturas' }, '← Volver a la lista'))),
      emisor.nombre ? null : h('div', { class: 'aviso-error tarjeta' },
        'Todavía no has rellenado tus datos (nombre, NIF, dirección). Hazlo en «Mis datos para las facturas», ',
        h('a', { href: '#facturas' }, 'en la lista de facturas'), '.'),
      h('div', { class: 'tarjeta' },
        h('h2', {}, 'Datos de la factura'),
        h('p', { class: 'ayuda' }, 'Número: ', numero, id ? '' : ' (se asigna al guardar, siguiendo el orden de la serie)'),
        h('div', { class: 'fila-form' },
          campo('Fecha', c.fecha), campo('Vencimiento (opcional)', c.vencimiento), campo('Serie', c.serie),
          plantillas.length ? campo('Plantilla', c.plantilla) : h('span', { class: 'etiqueta aviso' }, 'No hay plantillas: crea una en «Plantillas de factura»'))),
      h('div', { class: 'tarjeta' },
        h('h2', {}, 'Cliente'),
        h('div', { class: 'fila-form' },
          campo('Nombre', c.cliente_nombre, '18rem'), campo('NIF', c.cliente_nif), campo('Correo (opcional)', c.cliente_email, '14rem')),
        h('div', { class: 'fila-form', style: 'margin-top:.75rem' }, campo('Dirección', c.cliente_direccion, '20rem'))),
      h('div', { class: 'tarjeta' },
        h('h2', {}, 'Líneas'),
        h('p', { class: 'ayuda' }, 'Escribe los precios sin IVA. Para un abono o descuento, pon el precio en negativo.'),
        h('div', { class: 'tabla-contenedor' }, h('table', { class: 'tabla-edicion' },
          h('thead', {}, h('tr', {},
            h('th', { style: 'width:45%' }, 'Concepto'), h('th', {}, 'Cantidad'), h('th', {}, 'Precio (€)'),
            h('th', {}, 'IVA'), h('th', { class: 'num' }, 'Importe'), h('th', { class: 'acciones' }, ''))),
          cuerpoLineas)),
        h('div', { class: 'fila-form', style: 'margin:.75rem 0' },
          h('button', {
            type: 'button',
            onclick: () => {
              const ultima = filas[filas.length - 1];
              const f = filaLinea({ concepto: '', cantidad: 100, precio_cent: 0, iva_pct: ultima ? Number(ultima.iva.value) : 21 });
              f.concepto.focus();
              recalcular();
            },
          }, '+ Añadir línea'),
          campo('Retención de IRPF', c.irpf)),
        zonaTotales,
        campo('Notas', c.notas)),
      h('div', { class: 'barra-acciones' }, guardar),
    ].filter(Boolean));

    recalcular();
    actualizarNumero();
    if (!id) c.cliente_nombre.focus();
  }

  CountIA.registrarVista('facturas', { titulo: 'Facturas', render });
})();
