/* Se añade a la página de una factura con ?imprimir=1: abre el diálogo de imprimir del navegador
 * (desde ahí también se puede «Guardar como PDF»). */
'use strict';
window.addEventListener('load', () => setTimeout(() => window.print(), 300));
