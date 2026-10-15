# Notificador Universitario

App de escritorio para MIeL (Electron + TypeScript). Especificación: <https://claude.ai/artifact/MHQHqZqrVqSqQ281pVFw77>

## Comandos

| Comando | Qué hace |
| --- | --- |
| `npm install` | Instala dependencias y descarga Electron |
| `npm run dev:fake` | Abre la app contra un MIeL falso local (no toca el sitio real) |
| `npm run dev` | Abre la app contra el MIeL real; solo sincroniza con el botón "Actualizar ahora" |
| `npm run dev:auto` | Igual, con la sincronización automática prendida |
| `npm run capturar` | Guarda páginas reales de MIeL en `muestras/` (fuera de git) para escribir la lectura |
| `npm test` | Tests de la lógica |
| `npm run build` | Chequeo de tipos y build de producción en `out/` |

El MIeL falso (`scripts/fake-miel.mjs`) define ahí mismo su cuenta de prueba y guarda sus datos en una carpeta aparte (`… (pruebas)`), sin mezclarse con la cuenta real.

## Estructura

- `src/core/`: la lógica. Es la única parte que habla con MIeL y no depende de Electron.
- `src/main/`: proceso principal de Electron: ventana, archivos encriptados y peticiones con el motor de Chrome.
- `src/preload/`: puente entre la interfaz y la lógica (`window.app`).
- `src/renderer/`: la interfaz (React). Nunca se conecta a MIeL.
- `src/shared/`: tipos compartidos entre interfaz y lógica.
- `fixtures/miel/`: páginas con la estructura de MIeL y datos inventados, para los tests y el MIeL falso.

## Etapa 1: solo lectura

- [x] Inicio de sesión
- [x] Base de datos encriptada
- [x] Sincronización con horarios, con el texto de los mensajes, las publicaciones de docentes en los foros y el historial de cada práctica
- [x] Freno de emergencia
- [ ] Panel y materias (el panel está; de materias, la lógica, y la pantalla espera el diseño)
- [x] Recordatorios (la lógica; la pantalla espera el diseño)
- [x] Notificaciones
