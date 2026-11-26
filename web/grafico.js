/* Gráficos SVG hechos a mano (sin librerías ni CDN). Los importes llegan en céntimos. */
'use strict';

const CountIAGrafico = (() => {
  const NS = 'http://www.w3.org/2000/svg';

  function s(etiqueta, attrs, ...hijos) {
    const el = document.createElementNS(NS, etiqueta);
    for (const [k, v] of Object.entries(attrs || {})) el.setAttribute(k, v);
    for (const h of hijos) el.append(h instanceof Node ? h : document.createTextNode(String(h)));
    return el;
  }

  /** Paso "redondo" (1, 2, 5 × 10^n) para unas 4-5 divisiones. */
  function pasoRedondo(max) {
    if (max <= 0) return 1;
    const bruto = max / 4;
    const mag = Math.pow(10, Math.floor(Math.log10(bruto)));
    const f = bruto / mag;
    return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * mag;
  }

  /** Etiqueta corta del eje en euros: 1.500 €, 12 k€, 1,2 M€ */
  function corto(cent) {
    const e = cent / 100;
    const abs = Math.abs(e);
    if (abs >= 1e6) return (e / 1e6).toLocaleString('es-ES', { maximumFractionDigits: 1 }) + ' M€';
    if (abs >= 1e4) return (e / 1e3).toLocaleString('es-ES', { maximumFractionDigits: 1 }) + ' k€';
    return e.toLocaleString('es-ES', { maximumFractionDigits: 0 }) + ' €';
  }

  /**
   * Barras agrupadas por mes: ingresos (verde) y gastos (rojo, en positivo).
   * datos: [{ mes: 'AAAA-MM', ingresos_cent, gastos_cent }]
   */
  function barrasMensuales(datos) {
    const W = 960, H = 340, mi = 84, md = 12, ms = 14, mb = 46;
    const ancho = W - mi - md, alto = H - ms - mb;
    const max = Math.max(1, ...datos.map(d => Math.max(d.ingresos_cent, -d.gastos_cent)));
    const paso = pasoRedondo(max);
    const tope = Math.ceil(max / paso) * paso;
    const y = v => ms + alto - (v / tope) * alto;

    const svg = s('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': 'Ingresos y gastos por mes' });
    for (let v = 0; v <= tope + 1; v += paso) {
      svg.append(
        s('line', { x1: mi, x2: W - md, y1: y(v), y2: y(v), class: 'eje', 'stroke-dasharray': v ? '3 4' : '' }),
        s('text', { x: mi - 8, y: y(v) + 4, 'text-anchor': 'end' }, corto(v)));
    }
    const n = Math.max(datos.length, 1);
    const grupo = ancho / n;
    const barra = Math.max(3, Math.min(34, grupo * 0.36));
    const saltoEtiqueta = Math.ceil(n / 14);
    datos.forEach((d, i) => {
      const cx = mi + grupo * i + grupo / 2;
      const nombre = CountIA.mes(d.mes);
      const barraDe = (valor, x, color, texto) => {
        const alt = Math.max(0, y(0) - y(valor));
        return s('rect', { x, y: y(valor), width: barra, height: alt, rx: 3, style: `fill: var(${color})` },
          s('title', {}, `${nombre} · ${texto}: ${CountIA.euros(valor)}`));
      };
      svg.append(
        barraDe(d.ingresos_cent, cx - barra - 1, '--ingreso', 'Ingresos'),
        barraDe(-d.gastos_cent, cx + 1, '--gasto', 'Gastos'));
      if (i % saltoEtiqueta === 0) {
        svg.append(s('text', { x: cx, y: H - mb + 20, 'text-anchor': 'middle' }, CountIA.mes(d.mes, true)));
      }
    });
    return svg;
  }

  /**
   * Barras horizontales: [{ nombre, color, valor_cent }] (valores positivos).
   */
  function barrasHorizontales(filas) {
    const alturaFila = 36, mi = 235, md = 115, W = 620;
    const H = Math.max(1, filas.length) * alturaFila + 8;
    const max = Math.max(1, ...filas.map(f => f.valor_cent));
    const ancho = W - mi - md;
    const svg = s('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', class: 'horizontal' });
    filas.forEach((f, i) => {
      const y = 4 + i * alturaFila;
      const largo = Math.max(2, (f.valor_cent / max) * ancho);
      const nombre = f.nombre.length > 27 ? f.nombre.slice(0, 26) + '…' : f.nombre;
      svg.append(
        s('text', { x: mi - 10, y: y + alturaFila / 2 + 4, 'text-anchor': 'end' }, nombre),
        s('rect', { x: mi, y: y + 5, width: largo, height: alturaFila - 10, rx: 4, fill: f.color },
          s('title', {}, `${f.nombre}: ${CountIA.euros(f.valor_cent)}`)),
        s('text', { x: mi + largo + 8, y: y + alturaFila / 2 + 4 }, CountIA.euros(f.valor_cent)));
    });
    return svg;
  }

  return { barrasMensuales, barrasHorizontales };
})();
