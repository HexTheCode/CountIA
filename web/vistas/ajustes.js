/* Vista "Copias y ajustes": copias de seguridad, configuración y perfiles de banco. */
'use strict';

(() => {
  const { h, vaciar, api, aviso, intentar } = CountIA;

  function tamano(bytes) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toLocaleString('es-ES', { maximumFractionDigits: 0 })} KB`;
    return `${(bytes / 1024 / 1024).toLocaleString('es-ES', { maximumFractionDigits: 1 })} MB`;
  }

  async function render(cont) {
    const zonaCopias = h('div');
    const zonaAjustes = h('div');
    const zonaActualizacion = h('div');
    const zonaPerfiles = h('div', { class: 'tabla-contenedor' });

    cont.append(
      h('h1', {}, 'Copias y ajustes'),
      h('div', { class: 'tarjeta' }, h('h2', {}, 'Copias de seguridad'), zonaCopias),
      h('div', { class: 'tarjeta' }, h('h2', {}, 'Actualizaciones'), zonaActualizacion),
      h('div', { class: 'tarjeta' }, h('h2', {}, 'Ajustes'), zonaAjustes),
      h('details', { class: 'tarjeta' },
        h('summary', {}, h('strong', {}, 'Perfiles de banco (avanzado)')),
        h('p', { class: 'ayuda' },
          'Un perfil indica cómo leer el extracto de un banco concreto. El perfil genérico detecta casi todo solo; ',
          'si un banco no se lee bien, se puede añadir un perfil sin reinstalar el programa. Al importar se prueban ',
          'todos los perfiles activos y se usa el que lee más movimientos.'),
        h('p', { class: 'ayuda' }, 'Ejemplo de configuración CSV o Excel con columnas fijas (se cuentan desde 1):'),
        h('pre', { class: 'codigo' }, JSON.stringify({
          separador: ';', decimal: 'coma', formatos_fecha: ['%d/%m/%Y'], saltar_inicio: 4, saltar_fin: 1,
          columnas: { fecha: 1, concepto: 3, importe: 4, saldo: 5 },
        }, null, 2)),
        zonaPerfiles));

    await Promise.all([pintarCopias(zonaCopias), pintarActualizacion(zonaActualizacion),
      pintarAjustes(zonaAjustes), pintarPerfiles(zonaPerfiles)]);
  }

  async function pintarActualizacion(zona, estado) {
    const a = estado || await intentar(() => api('GET', '/api/actualizacion'));
    if (!a) return;
    CountIA.pintarBandaActualizacion(a);

    const automatico = h('input', {
      type: 'checkbox', id: 'aj-actualizar', checked: a.buscar_automaticamente,
      onchange: async () => {
        if (await intentar(() => api('PUT', '/api/ajustes', { buscar_actualizaciones: automatico.checked }))) {
          aviso('Ajuste guardado');
        }
      },
    });
    const buscar = h('button', {
      type: 'button',
      onclick: async () => {
        buscar.disabled = true;
        buscar.textContent = 'Buscando…';
        const r = await intentar(() => api('POST', '/api/actualizacion/comprobar'));
        if (r) pintarActualizacion(zona, r);
        else { buscar.disabled = false; buscar.textContent = 'Buscar ahora'; }
      },
    }, 'Buscar ahora');

    let estadoTexto;
    if (a.disponible) {
      estadoTexto = h('div', {},
        h('p', {}, h('strong', {}, `Hay una versión nueva: ${a.disponible.version}`), ` (tienes la ${a.version_actual}).`),
        a.disponible.notas ? h('div', { class: 'notas-version' }, a.disponible.notas) : null,
        a.puede_instalar
          ? h('p', {}, h('button', {
            type: 'button', class: 'principal',
            onclick: () => CountIA.instalarActualizacion(a.disponible.version),
          }, 'Actualizar ahora'))
          : h('p', { class: 'ayuda' }, 'La actualización automática solo funciona en Windows.'));
    } else if (a.comprobado && !a.error) {
      estadoTexto = h('p', {}, `Tienes la última versión (${a.version_actual}). Comprobado el ${a.comprobado}.`);
    } else {
      estadoTexto = h('p', {}, `Versión instalada: ${a.version_actual}.`);
    }

    vaciar(zona).append(...[
      estadoTexto,
      a.error ? h('p', { class: 'aviso-error' }, a.error) : null,
      h('div', { class: 'fila-form' }, buscar),
      h('p', {}, h('label', { for: 'aj-actualizar' }, automatico, ' Buscar actualizaciones automáticamente (una vez al día)')),
      h('p', { class: 'ayuda' },
        'Para comprobarlo, CountIA descarga de internet un pequeño fichero con el número de la última versión. ',
        'No envía ninguno de tus datos. Las actualizaciones van firmadas y CountIA comprueba la firma antes de instalarlas.'),
    ].filter(Boolean));
  }

  async function pintarCopias(zona) {
    const d = await intentar(() => api('GET', '/api/copias'));
    if (!d) return;
    vaciar(zona).append(
      h('p', { class: 'ayuda' },
        `Cada día, al abrir CountIA, se guarda automáticamente una copia de todos los datos. Se conservan las últimas ${d.conservar}. `,
        'Para mayor seguridad, exporta de vez en cuando una copia y guárdala en un USB o en la nube.'),
      h('div', { class: 'fila-form' },
        h('a', { class: 'boton principal', href: '/api/copias/exportar', download: '' }, '⬇ Exportar copia ahora')),
      h('p', { class: 'ayuda' }, 'Carpeta de las copias automáticas: ', h('code', {}, d.carpeta)),
      d.copias.length
        ? h('div', { class: 'tabla-contenedor' }, h('table', {},
          h('thead', {}, h('tr', {}, h('th', {}, 'Copia'), h('th', {}, 'Fecha'), h('th', { class: 'num' }, 'Tamaño'))),
          h('tbody', {}, d.copias.slice(0, 10).map(c => h('tr', {},
            h('td', {}, c.nombre), h('td', {}, CountIA.fecha(c.fecha) + ' ' + c.fecha.slice(11)),
            h('td', { class: 'num' }, tamano(c.bytes)))))))
        : h('p', { class: 'vacio' }, 'Todavía no hay copias automáticas (se crean al arrancar, a partir del segundo día de uso).'));
  }

  async function pintarAjustes(zona) {
    const a = await intentar(() => api('GET', '/api/ajustes'));
    if (!a) return;
    const puerto = h('input', { type: 'number', min: '1024', max: '65535', value: String(a.puerto), style: 'width:8rem' });
    const navegador = h('input', { type: 'checkbox', checked: a.abrir_navegador, id: 'aj-nav' });
    const https = h('input', { type: 'checkbox', checked: a.https, id: 'aj-https' });
    const autoarranque = a.autoarranque === null ? null
      : h('input', { type: 'checkbox', checked: a.autoarranque, id: 'aj-auto' });
    const avisoReinicio = h('p', { class: 'aviso-error', hidden: !a.reinicio_pendiente },
      'Cierra CountIA y vuelve a abrirlo para aplicar el cambio de puerto o de HTTPS.');

    // Solo se envía el arranque automático si cambia: activarlo instala el programa.
    const guardar = async () => {
      const datos = { puerto: Number(puerto.value), abrir_navegador: navegador.checked, https: https.checked };
      if (autoarranque && autoarranque.checked !== a.autoarranque) datos.autoarranque = autoarranque.checked;
      const r = await intentar(() => api('PUT', '/api/ajustes', datos));
      if (!r) return;
      aviso('Ajustes guardados');
      pintarAjustes(zona);
    };

    // Hay una versión instalada que arranca sola, pero la abierta ahora es otra (p. ej. una nueva
    // descargada): se ofrece sustituir la instalada por esta.
    const otraVersion = a.autoarranque && a.instalada === false ? h('div', { class: 'aviso-error' },
      h('p', {}, 'Esta copia de CountIA no es la que está instalada en el ordenador. ',
        'Si es una versión nueva, instálala para que sea la que se abra al encender el ordenador.'),
      h('button', {
        type: 'button', class: 'principal',
        onclick: async () => {
          if (await intentar(() => api('PUT', '/api/ajustes', { autoarranque: true }))) {
            aviso('Versión instalada');
            pintarAjustes(zona);
          }
        },
      }, 'Instalar esta versión')) : null;

    vaciar(zona).append(...[
      otraVersion,
      autoarranque ? h('p', {}, h('label', { for: 'aj-auto' }, autoarranque, ' Abrir CountIA automáticamente al encender el ordenador'),
        h('span', { class: 'ayuda', style: 'display:block;margin-left:2rem' },
          'Al activarlo, CountIA se instala en este ordenador y se crea un acceso directo en el escritorio ',
          'y en el menú Inicio.')) : null,
      h('p', {}, h('label', { for: 'aj-nav' }, navegador, ' Abrir esta página en el navegador al arrancar CountIA')),
      h('p', {}, h('label', { for: 'aj-https' }, https, ' Usar conexión cifrada (HTTPS)'),
        h('span', { class: 'ayuda', style: 'display:block;margin-left:2rem' },
          'No es necesario: CountIA solo es accesible desde este ordenador. Si lo activas, el navegador ',
          'mostrará un aviso de seguridad la primera vez porque el certificado es propio; puedes aceptarlo.')),
      h('div', { class: 'fila-form' },
        h('div', { class: 'campo' }, h('label', {}, 'Puerto'), puerto),
        h('button', { type: 'button', class: 'principal', onclick: guardar }, 'Guardar ajustes')),
      avisoReinicio,
      h('p', { class: 'ayuda' }, 'Carpeta de datos: ', h('code', {}, a.carpeta_datos), ` · CountIA ${a.version}`),
    ].filter(Boolean));
  }

  async function pintarPerfiles(zona) {
    const perfiles = await intentar(() => api('GET', '/api/perfiles'));
    if (!perfiles) return;
    const fila = (p) => {
      const nuevo = !p.id;
      const nombre = h('input', { type: 'text', value: p.nombre, size: 22, 'aria-label': 'Nombre', placeholder: 'Nombre del banco' });
      const formato = h('select', {}, h('option', { value: 'auto' }, 'Automático'),
        h('option', { value: 'csv' }, 'CSV'), h('option', { value: 'excel' }, 'Excel'), h('option', { value: 'xml' }, 'XML'));
      formato.value = p.formato;
      const activo = h('input', { type: 'checkbox', checked: p.activo, 'aria-label': 'Activo' });
      const config = h('textarea', { rows: 4, cols: 44, spellcheck: false, 'aria-label': 'Configuración JSON' },
        JSON.stringify(p.config, null, 2));
      const guardar = h('button', {
        type: 'button', class: nuevo ? 'principal' : '',
        onclick: async () => {
          let cfg;
          try { cfg = JSON.parse(config.value || '{}'); } catch (e) { aviso('La configuración no es JSON válido: ' + e.message, 'error'); return; }
          const d = { nombre: nombre.value, formato: formato.value, config: cfg, activo: activo.checked };
          const ok = await intentar(() => nuevo ? api('POST', '/api/perfiles', d) : api('PUT', `/api/perfiles/${p.id}`, d));
          if (ok === undefined) return;
          aviso('Perfil guardado');
          pintarPerfiles(zona);
        },
      }, nuevo ? '+ Añadir' : 'Guardar');
      const borrar = nuevo ? null : h('button', {
        type: 'button', class: 'peligro',
        onclick: async () => {
          if (!confirm(`¿Borrar el perfil «${p.nombre}»?`)) return;
          if (await intentar(() => api('DELETE', `/api/perfiles/${p.id}`)) === undefined) return;
          pintarPerfiles(zona);
        },
      }, 'Borrar');
      return h('tr', {}, h('td', {}, nombre), h('td', {}, formato), h('td', {}, activo), h('td', {}, config),
        h('td', { class: 'acciones' }, h('div', { class: 'fila-form' }, guardar, borrar)));
    };
    vaciar(zona).append(h('table', { class: 'tabla-edicion' },
      h('thead', {}, h('tr', {}, h('th', {}, 'Nombre'), h('th', {}, 'Formato'), h('th', {}, 'Activo'),
        h('th', {}, 'Configuración'), h('th', { class: 'acciones' }, ''))),
      h('tbody', {}, perfiles.map(fila), fila({ id: 0, nombre: '', formato: 'csv', config: {}, activo: true }))));
  }

  CountIA.registrarVista('ajustes', { titulo: 'Copias y ajustes', render });
})();
