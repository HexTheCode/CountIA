/* CountIA — núcleo del frontend: utilidades, llamadas a la API y navegación.
 * Sin dependencias ni paso de build. Cada vista vive en web/vistas/*.js y se registra con
 * CountIA.registrarVista(nombre, { titulo, render(contenedor) }). */
'use strict';

const CountIA = (() => {
  const vistas = {};

  // --- DOM ------------------------------------------------------------------------------

  /** Crea un elemento: h('button', { class: 'x', onclick: fn }, 'texto', otroNodo) */
  function h(etiqueta, attrs, ...hijos) {
    const el = document.createElement(etiqueta);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v === undefined || v === null || v === false) continue;
      if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
      else if (k === 'class') el.className = v;
      else if (k === 'style') el.setAttribute('style', v);
      else if (k === 'dataset') Object.assign(el.dataset, v);
      else if (k in el && typeof v !== 'string') el[k] = v;
      else if (k === 'value') el.value = v;
      else el.setAttribute(k, v === true ? '' : v);
    }
    for (const hijo of hijos.flat()) {
      if (hijo === null || hijo === undefined || hijo === false) continue;
      el.append(hijo instanceof Node ? hijo : document.createTextNode(String(hijo)));
    }
    return el;
  }

  function vaciar(el) { while (el.firstChild) el.removeChild(el.firstChild); return el; }

  // --- API ------------------------------------------------------------------------------

  async function api(metodo, url, cuerpo) {
    const opciones = { method: metodo, headers: { 'X-CountIA': '1' } };
    if (cuerpo instanceof FormData) {
      // Se envía ya convertido a bytes (el mismo multipart/form-data): en la ventana de escritorio,
      // WebKitGTK se cuelga si el cuerpo de una petición es un FormData o un Blob.
      const multipart = new Response(cuerpo);
      opciones.headers['Content-Type'] = multipart.headers.get('Content-Type');
      opciones.body = await multipart.arrayBuffer();
    } else if (cuerpo instanceof Blob) {
      throw new Error('api(): los ficheros se envían dentro de un FormData');
    } else if (cuerpo !== undefined) {
      opciones.headers['Content-Type'] = 'application/json';
      opciones.body = JSON.stringify(cuerpo);
    }
    let resp;
    try {
      resp = await fetch(url, opciones);
    } catch (e) {
      throw new Error('No se puede conectar con CountIA. ¿Está la aplicación abierta?');
    }
    if (resp.status === 204) return null;
    const datos = await resp.json().catch(() => null);
    if (!resp.ok) throw new Error((datos && datos.error) || `Error ${resp.status}`);
    return datos;
  }

  // --- Avisos ---------------------------------------------------------------------------

  function aviso(mensaje, tipo) {
    const el = h('div', { class: 'aviso' + (tipo === 'error' ? ' error' : ''), role: 'status' }, mensaje);
    document.getElementById('avisos').append(el);
    setTimeout(() => el.remove(), tipo === 'error' ? 8000 : 4000);
  }

  /** Ejecuta una acción mostrando los errores como aviso. */
  async function intentar(fn) {
    try { return await fn(); } catch (e) { aviso(e.message, 'error'); return undefined; }
  }

  // --- Formato --------------------------------------------------------------------------

  /** Céntimos (entero) a "1.234,56 €" sin pasar por coma flotante. */
  function euros(cent, conSigno) {
    if (cent === null || cent === undefined) return '';
    const negativo = cent < 0;
    const abs = Math.abs(cent);
    const entera = Math.floor(abs / 100).toString().replace(/\B(?=(\d{3})+(?!\d))/g, '.');
    const dec = String(abs % 100).padStart(2, '0');
    const signo = negativo ? '−' : (conSigno && cent > 0 ? '+' : '');
    return `${signo}${entera},${dec} €`;
  }

  function claseImporte(cent) { return cent > 0 ? 'ingreso' : (cent < 0 ? 'gasto' : ''); }

  /** "2026-11-03" → "03/11/2026" */
  function fecha(iso) {
    if (!iso) return '';
    const [a, m, d] = iso.slice(0, 10).split('-');
    return `${d}/${m}/${a}`;
  }

  const MESES = ['enero', 'febrero', 'marzo', 'abril', 'mayo', 'junio', 'julio', 'agosto',
    'septiembre', 'octubre', 'noviembre', 'diciembre'];

  /** "2026-11" → "noviembre 2026" */
  function mes(aaaamm, corto) {
    const [a, m] = aaaamm.split('-');
    const n = MESES[Number(m) - 1] || m;
    return corto ? `${n.slice(0, 3)} ${a.slice(2)}` : `${n} ${a}`;
  }

  // --- Fechas y atajos de periodo -------------------------------------------------------

  function iso(d) {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  }

  const ATAJOS = [
    ['mes', 'Este mes'],
    ['mes_pasado', 'Mes pasado'],
    ['trimestre', 'Este trimestre'],
    ['trimestre_pasado', 'Trimestre pasado'],
    ['anio', 'Este año'],
    ['anio_pasado', 'Año pasado'],
    ['todo', 'Todo'],
  ];

  /** Devuelve [desde, hasta] (AAAA-MM-DD) para un atajo. */
  function rango(atajo, hoy = new Date()) {
    const a = hoy.getFullYear();
    const m = hoy.getMonth();
    const d = (y, mo, dia) => iso(new Date(y, mo, dia));
    const t = Math.floor(m / 3) * 3;
    switch (atajo) {
      case 'mes': return [d(a, m, 1), d(a, m + 1, 0)];
      case 'mes_pasado': return [d(a, m - 1, 1), d(a, m, 0)];
      case 'trimestre': return [d(a, t, 1), d(a, t + 3, 0)];
      case 'trimestre_pasado': return [d(a, t - 3, 1), d(a, t, 0)];
      case 'anio': return [d(a, 0, 1), d(a, 11, 31)];
      case 'anio_pasado': return [d(a - 1, 0, 1), d(a - 1, 11, 31)];
      default: return ['', ''];
    }
  }

  /** Botones de atajos + campos desde/hasta. `estado` tiene {desde, hasta, atajo}. */
  function selectorPeriodo(estado, alCambiar) {
    const desde = h('input', { type: 'date', value: estado.desde || '', 'aria-label': 'Desde' });
    const hasta = h('input', { type: 'date', value: estado.hasta || '', 'aria-label': 'Hasta' });
    const botones = ATAJOS.map(([clave, texto]) => h('button', {
      type: 'button',
      class: estado.atajo === clave ? 'activo' : '',
      onclick: () => {
        [estado.desde, estado.hasta] = rango(clave);
        estado.atajo = clave;
        desde.value = estado.desde;
        hasta.value = estado.hasta;
        botones.forEach((b, i) => b.classList.toggle('activo', ATAJOS[i][0] === clave));
        alCambiar();
      },
    }, texto));
    const manual = () => {
      estado.desde = desde.value;
      estado.hasta = hasta.value;
      estado.atajo = null;
      botones.forEach(b => b.classList.remove('activo'));
      alCambiar();
    };
    desde.addEventListener('change', manual);
    hasta.addEventListener('change', manual);
    return {
      atajos: h('div', { class: 'atajos', role: 'group', 'aria-label': 'Periodo' }, botones),
      campos: [
        h('div', { class: 'campo' }, h('label', {}, 'Desde'), desde),
        h('div', { class: 'campo' }, h('label', {}, 'Hasta'), hasta),
      ],
    };
  }

  // --- Categorías (caché compartida) ----------------------------------------------------

  let categoriasCache = null;

  async function categorias(recargar) {
    if (!categoriasCache || recargar) categoriasCache = await api('GET', '/api/categorias');
    return categoriasCache;
  }

  function invalidarCategorias() { categoriasCache = null; }

  /** <select> de categorías. `extra` son opciones previas [[valor, texto], …]. */
  function selectCategorias(lista, valor, extra = []) {
    const s = h('select', {},
      extra.map(([v, t]) => h('option', { value: v }, t)),
      lista.map(c => h('option', { value: String(c.id) }, c.nombre)));
    s.value = valor === null || valor === undefined ? (extra[0] ? extra[0][0] : '') : String(valor);
    return s;
  }

  function query(obj) {
    const p = new URLSearchParams();
    for (const [k, v] of Object.entries(obj)) if (v !== '' && v !== null && v !== undefined) p.set(k, v);
    return p.toString();
  }

  // --- Navegación -----------------------------------------------------------------------

  function registrarVista(nombre, def) { vistas[nombre] = def; }

  async function navegar() {
    const nombre = (location.hash.slice(1).split('?')[0]) || 'movimientos';
    const vista = vistas[nombre];
    document.querySelectorAll('#menu a').forEach(a =>
      a.classList.toggle('activo', a.dataset.vista === nombre));
    const cont = vaciar(document.getElementById('contenido'));
    document.title = `${vista ? vista.titulo + ' · ' : ''}CountIA`;
    if (!vista) {
      cont.append(h('p', { class: 'vacio' }, 'Sección en preparación.'));
      return;
    }
    try {
      await vista.render(cont);
    } catch (e) {
      cont.append(h('div', { class: 'aviso-error' }, e.message));
    }
    cont.focus({ preventScroll: true });
  }

  // --- Actualizaciones -------------------------------------------------------------------

  /** Muestra (u oculta) la banda «Hay una versión nueva» según el estado de /api/actualizacion. */
  function pintarBandaActualizacion(estado) {
    const banda = document.getElementById('banda-actualizacion');
    const d = estado && estado.disponible;
    banda.hidden = !(d && estado.puede_instalar);
    if (banda.hidden) return;
    vaciar(banda).append(
      h('span', {}, h('strong', {}, `Hay una versión nueva de CountIA: ${d.version}.`),
        ' Se instala en unos segundos y tus datos se conservan.'),
      h('button', { type: 'button', class: 'principal', onclick: () => instalarActualizacion(d.version) },
        'Actualizar ahora'),
      h('a', { href: '#ajustes' }, 'Ver novedades'));
  }

  async function comprobarActualizacion() {
    try { pintarBandaActualizacion(await api('GET', '/api/actualizacion')); } catch (e) { /* sin aviso */ }
  }

  /** Pantalla de espera a toda la ventana, mientras CountIA se actualiza y se reinicia. */
  function espera(titulo, texto) {
    let capa = document.getElementById('espera');
    if (!capa) {
      capa = h('div', { id: 'espera', role: 'alertdialog', 'aria-live': 'assertive' });
      document.body.append(capa);
    }
    vaciar(capa).append(h('div', { class: 'tarjeta' }, h('h2', {}, titulo), h('p', {}, texto)));
    return capa;
  }

  async function instalarActualizacion(version) {
    const pregunta = `¿Instalar la versión ${version} de CountIA?\n\n` +
      'Antes se guarda una copia de seguridad de tus datos. CountIA se cerrará y se volverá a ' +
      'abrir solo en unos segundos.';
    if (!confirm(pregunta)) return;
    const capa = espera(`Instalando la versión ${version}…`,
      'Descargando la actualización. No cierres esta página: se recargará sola.');
    try {
      await api('POST', '/api/actualizacion/instalar');
    } catch (e) {
      capa.remove();
      aviso(e.message, 'error');
      return;
    }
    espera(`Instalando la versión ${version}…`, 'CountIA se está reiniciando. Esta página se recargará sola.');
    const limite = Date.now() + 2 * 60 * 1000;
    while (Date.now() < limite) {
      await new Promise(r => setTimeout(r, 1500));
      try {
        const s = await (await fetch('/api/salud', { cache: 'no-store' })).json();
        if (s.version === version) { location.reload(); return; }
      } catch (e) { /* todavía reiniciando */ }
    }
    espera('CountIA está tardando en volver',
      'Ábrelo desde el acceso directo del escritorio. Si no arranca, la versión anterior sigue en la carpeta del programa.');
  }

  function iniciar() {
    window.addEventListener('hashchange', navegar);
    navegar();
    comprobarActualizacion();
  }

  return {
    h, vaciar, api, aviso, intentar, euros, claseImporte, fecha, mes, iso, rango,
    selectorPeriodo, categorias, invalidarCategorias, selectCategorias, query,
    registrarVista, iniciar, navegar, pintarBandaActualizacion, instalarActualizacion,
  };
})();

document.addEventListener('DOMContentLoaded', CountIA.iniciar);
