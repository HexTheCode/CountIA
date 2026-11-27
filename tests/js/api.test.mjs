// Tests del núcleo del frontend (web/app.js), sin navegador ni dependencias:
//   node --test tests/js/
// app.js se carga en un contexto aislado con un `fetch` falso que anota lo que se envía.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const CODIGO = readFileSync(new URL('../../web/app.js', import.meta.url), 'utf8');

/** Carga app.js. `responder(url, opciones)` hace de servidor; por defecto, `{"ok": true}`. */
function cargarApp(responder = () => Response.json({ ok: true })) {
  const enviadas = [];
  const contexto = vm.createContext({
    document: { addEventListener() {}, getElementById() { return null; } },
    location: { hash: '' },
    console, setTimeout, URLSearchParams, FormData, Blob, Response,
    fetch: async (url, opciones) => {
      enviadas.push({ url, opciones });
      return responder(url, opciones);
    },
  });
  vm.runInContext(CODIGO, contexto, { filename: 'web/app.js' });
  return { CountIA: vm.runInContext('CountIA', contexto), enviadas };
}

test('api() envía JSON con la cabecera X-CountIA', async () => {
  const { CountIA, enviadas } = cargarApp();
  assert.deepEqual(await CountIA.api('PUT', '/api/categorias/3', { nombre: 'Gasóleo' }), { ok: true });
  const { url, opciones } = enviadas[0];
  assert.equal(url, '/api/categorias/3');
  assert.equal(opciones.method, 'PUT');
  assert.equal(opciones.headers['X-CountIA'], '1');
  assert.equal(opciones.headers['Content-Type'], 'application/json');
  assert.equal(opciones.body, '{"nombre":"Gasóleo"}');
});

test('api() envía un FormData como bytes multipart, nunca como FormData ni Blob', async () => {
  const { CountIA, enviadas } = cargarApp();
  const datos = new Uint8Array([0x50, 0x4b, 0x03, 0x04, 0xff, 0x00, 0x0d, 0x0a]);
  const fd = new FormData();
  fd.append('fichero', new File([datos], 'extracto-ñ.xls'), 'extracto-ñ.xls');
  await CountIA.api('POST', '/api/importar/previsualizar', fd);

  const { opciones } = enviadas[0];
  assert.equal(opciones.headers['X-CountIA'], '1');
  // El ArrayBuffer viene de otro contexto de vm: se comprueba por su etiqueta, no con instanceof.
  assert.equal(Object.prototype.toString.call(opciones.body), '[object ArrayBuffer]');
  assert.match(opciones.headers['Content-Type'], /^multipart\/form-data; boundary=/);

  // Lo que recibiría el servidor: el mismo fichero, con su nombre y sus bytes.
  const recibido = await new Response(opciones.body, {
    headers: { 'Content-Type': opciones.headers['Content-Type'] },
  }).formData();
  const fichero = recibido.get('fichero');
  assert.equal(fichero.name, 'extracto-ñ.xls');
  assert.deepEqual(new Uint8Array(await fichero.arrayBuffer()), datos);
});

test('api() no acepta un Blob suelto como cuerpo', async () => {
  const { CountIA, enviadas } = cargarApp();
  await assert.rejects(CountIA.api('POST', '/api/x', new Blob(['a'])), /FormData/);
  assert.equal(enviadas.length, 0);
});

test('api() lanza el mensaje de {"error"} del servidor', async () => {
  const { CountIA } = cargarApp(() => Response.json({ error: 'La fecha no es válida' }, { status: 400 }));
  await assert.rejects(CountIA.api('GET', '/api/movimientos'), { message: 'La fecha no es válida' });
});

test('api() devuelve null en un 204', async () => {
  const { CountIA } = cargarApp(() => new Response(null, { status: 204 }));
  assert.equal(await CountIA.api('DELETE', '/api/reglas/1'), null);
});
