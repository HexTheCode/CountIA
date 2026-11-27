'use strict';
const resultados = [];
function anotar(nombre, ok, detalle) {
  resultados.push({ nombre, ok, detalle });
  fetch('/api/paso', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-CountIA': '1' },
    body: JSON.stringify({ nombre, ok, detalle }) });
  const li = document.createElement('li');
  li.className = ok ? 'ok' : 'mal';
  li.textContent = `${ok ? 'OK' : 'FALLO'} · ${nombre} · ${detalle}`;
  document.getElementById('r').append(li);
}
async function paso(nombre, fn) {
  try { const d = await fn(); anotar(nombre, true, d); } catch (e) { anotar(nombre, false, String(e)); }
}
function bloque(bytes) {
  const a = new Uint8Array(bytes);
  for (let i = 0; i < bytes; i++) a[i] = (i * 31 + 7) & 255;
  return a;
}
const CASO = new URLSearchParams(location.search).get('caso') || 'todos';
async function subir(bytes, forma) {
  const datos = bloque(bytes);
  let suma = 0; for (const b of datos) suma = (suma + b) % 1000000007;
  const fichero = new File([datos], 'extracto-ñ.xls');
  const t = performance.now();
  let r;
  if (forma === 'formdata') {
    const fd = new FormData();
    fd.append('fichero', fichero);
    r = await fetch('/api/subir', { method: 'POST', headers: { 'X-CountIA': '1' }, body: fd });
  } else if (forma === 'formdata-texto') {
    const fd = new FormData();
    fd.append('fichero', new File([new TextDecoder('latin1').decode(datos)], 'extracto-ñ.xls'));
    r = await fetch('/api/subir', { method: 'POST', headers: { 'X-CountIA': '1' }, body: fd });
    const j = await r.json(); return `formdata-texto: ${JSON.stringify(j)}`;
  } else if (forma === 'formdata-response') {
    // lo que haría api(): el FormData se serializa a bytes antes de enviarlo
    const fd = new FormData();
    fd.append('fichero', fichero, fichero.name);
    const ser = new Response(fd);
    const tipo = ser.headers.get('Content-Type');
    r = await fetch('/api/subir', { method: 'POST', headers: { 'X-CountIA': '1', 'Content-Type': tipo }, body: await ser.arrayBuffer() });
  } else if (forma === 'blob') {
    r = await fetch('/api/subir-crudo', { method: 'POST', headers: { 'X-CountIA': '1', 'X-Nombre': encodeURIComponent(fichero.name) }, body: fichero });
  } else if (forma === 'arraybuffer') {
    r = await fetch('/api/subir-crudo', { method: 'POST', headers: { 'X-CountIA': '1', 'X-Nombre': encodeURIComponent(fichero.name) }, body: await fichero.arrayBuffer() });
  } else if (forma === 'multipart-manual') {
    // multipart construido a mano en un único ArrayBuffer: el servidor (axum Multipart) no cambia
    const limite = '----countia' + Math.random().toString(16).slice(2);
    const enc = new TextEncoder();
    const cab = enc.encode(`--${limite}\r\nContent-Disposition: form-data; name="fichero"; filename="${fichero.name}"\r\nContent-Type: application/octet-stream\r\n\r\n`);
    const pie = enc.encode(`\r\n--${limite}--\r\n`);
    const cuerpo = new Uint8Array(cab.length + datos.length + pie.length);
    cuerpo.set(cab, 0); cuerpo.set(new Uint8Array(await fichero.arrayBuffer()), cab.length); cuerpo.set(pie, cab.length + datos.length);
    r = await fetch('/api/subir', { method: 'POST', headers: { 'X-CountIA': '1', 'Content-Type': `multipart/form-data; boundary=${limite}` }, body: cuerpo });
  }
  const j = await r.json();
  if (j.bytes !== bytes || j.suma !== suma || j.nombre !== 'extracto-ñ.xls')
    throw new Error(`recibido ${JSON.stringify(j)}, esperado ${bytes} bytes suma ${suma}`);
  return `${bytes} bytes en ${Math.round(performance.now() - t)} ms`;
}
(async () => {
  await paso('origen', async () => location.href);
  await paso('GET JSON', async () => {
    const j = await (await fetch('/api/salud')).json();
    if (j.app !== 'CountIA') throw new Error(JSON.stringify(j));
    return JSON.stringify(j);
  });
  await paso('POST JSON con tildes', async () => {
    const cuerpo = { texto: 'Cañón € — ñandú', n: 123456789012 };
    const r = await fetch('/api/eco', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-CountIA': '1' }, body: JSON.stringify(cuerpo) });
    const j = await r.json();
    if (j.texto !== cuerpo.texto || j.n !== cuerpo.n) throw new Error(JSON.stringify(j));
    return `status ${r.status}`;
  });
  await paso('error 400 con {"error"}', async () => {
    const r = await fetch('/api/fallo');
    const j = await r.json();
    if (r.status !== 400 || !j.error) throw new Error(`${r.status} ${JSON.stringify(j)}`);
    return j.error;
  });
  await paso('cabecera Content-Disposition (CSV)', async () => {
    const r = await fetch('/api/csv');
    return `${r.headers.get('content-type')} · ${r.headers.get('content-disposition')} · ${(await r.text()).length} car.`;
  });
  const formas = CASO === 'todos' ? ['arraybuffer', 'multipart-manual', 'formdata-response', 'blob', 'formdata'] : [CASO];
  for (const forma of formas) {
    await paso(`${forma} 10 KB`, () => subir(10 * 1024, forma));
    await paso(`${forma} 5 MB`, () => subir(5 * 1024 * 1024, forma));
    await paso(`${forma} 24 MB`, () => subir(24 * 1024 * 1024, forma));
  }
  await paso('IPC de Tauri visible', async () => `__TAURI_INTERNALS__: ${typeof window.__TAURI_INTERNALS__}`);
  const fallos = resultados.filter(r => !r.ok).length;
  const fin = document.createElement('h2');
  fin.textContent = fallos ? `Terminado con ${fallos} fallos` : 'Terminado: todo correcto. Puedes cerrar la ventana.';
  document.body.append(fin);
  await fetch('/api/resultado', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-CountIA': '1' },
    body: JSON.stringify({ ua: navigator.userAgent, resultados }) });
})();
