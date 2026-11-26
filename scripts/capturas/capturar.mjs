// Hace capturas de las vistas de CountIA con un Firefox headless ya arrancado con
// --remote-debugging-port, a través de WebDriver BiDi (Node 22+ trae WebSocket).
// `firefox --screenshot` no sirve: captura antes de que la vista pinte los datos de la API.
//
// Uso: node capturar.mjs <puerto BiDi> <URL de CountIA> <carpeta de salida> <vista>...
// Cada vista es nombre:alto[:ancho[:origen]], con origen `viewport` (por defecto) o `document`
// (la página entera). Lo llama scripts/generar-capturas.sh.
import { writeFileSync } from 'node:fs';

const [, , puertoBidi, url, salida, ...vistas] = process.argv;
const ESPERA_DATOS_MS = 2500;

const ws = new WebSocket(`ws://127.0.0.1:${puertoBidi}/session`);
let ultimoId = 0;
const pendientes = new Map();

ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  const p = d.id && pendientes.get(d.id);
  if (!p) return;
  pendientes.delete(d.id);
  if (d.type === 'error') p.rechazar(new Error(`${d.error}: ${d.message}`));
  else p.resolver(d.result);
};

function orden(method, params) {
  return new Promise((resolver, rechazar) => {
    const id = ++ultimoId;
    pendientes.set(id, { resolver, rechazar });
    ws.send(JSON.stringify({ id, method, params }));
  });
}

const esperar = (ms) => new Promise((r) => setTimeout(r, ms));

await new Promise((r, e) => { ws.onopen = r; ws.onerror = e; });
await orden('session.new', { capabilities: {} });
const { contexts } = await orden('browsingContext.getTree', {});
const context = contexts[0].context;

for (const v of vistas) {
  const [nombre, alto, ancho = '1280', origen = 'viewport'] = v.split(':');
  await orden('browsingContext.setViewport', {
    context,
    viewport: { width: Number(ancho), height: Number(alto) },
    devicePixelRatio: 1,
  });
  // Pasar por about:blank obliga a recargar la app aunque solo cambie el hash.
  await orden('browsingContext.navigate', { context, url: 'about:blank', wait: 'complete' });
  await orden('browsingContext.navigate', { context, url: `${url}/#${nombre}`, wait: 'complete' });
  await esperar(ESPERA_DATOS_MS);
  const { data } = await orden('browsingContext.captureScreenshot', { context, origin: origen });
  writeFileSync(`${salida}/${nombre}.png`, Buffer.from(data, 'base64'));
  console.log(`  ${nombre}.png`);
}

await orden('session.end', {}).catch(() => {});
ws.close();
