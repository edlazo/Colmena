# Colmena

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
| `npm run instalador` | Arma el instalador de Windows en `dist/` (`Colmena Setup <versión>.exe`). La primera vez necesita internet: baja de GitHub NSIS y las herramientas para el ícono del .exe |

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
- [x] Panel y materias
- [x] Recordatorios
- [x] Notificaciones, con la app en segundo plano junto al reloj

Falta darla por buena: según la especificación, dos semanas de uso comparando lo que muestra la app con lo que se ve en MIeL.

## Etapa 2: actualizaciones

Las versiones nuevas llegan solas a cada PC con la app instalada: nadie vuelve a instalar a mano.

- [ ] Instalador de Windows (`npm run instalador`)
- [ ] Publicar cada versión como release de GitHub, en un repositorio aparte (el del código es privado y la app no puede leerlo)
- [ ] Búsqueda automática al abrir la app y una vez por día, con la descarga en segundo plano
- [ ] Botón "Actualizar" en la barra de arriba y aviso de Windows cuando hay una versión lista; si nadie lo toca, se instala al salir de la app
- [ ] En Cuenta, la versión instalada y "Buscar actualizaciones"
- [ ] Que actualizar conserve los datos, la sesión y los recordatorios, y nunca pase durante una entrega
- [ ] Sacar de la ventana "Actualizar ahora" y "Detener todo": la sincronización y el freno son automáticos, y "Detener todo" queda en el menú del ícono junto al reloj

Se da por buena cuando una versión publicada llega sola a una PC con la app instalada y se instala con el botón, sin perder datos ni la sesión.

## Etapa 3: entregas

Ninguna entrega sale sin confirmación: en MIeL una entrega no se puede borrar ni reemplazar.

- [ ] Elegir qué entregar: botón "Entregar" desde una práctica o un recordatorio enlazado, o arrastrando el archivo
- [ ] Revisar antes de enviar: el archivo (que no esté vacío y pese menos de 40 MB) y la práctica (si ya tiene una entrega y si es grupal)
- [ ] Confirmación con materia, práctica, docente destinatario, grupo, archivo y mensaje, y una cuenta regresiva de 10 segundos con "Deshacer" (se cancela si se cierra la app o salta el freno)
- [ ] Modo simulación: todos los pasos menos el envío
- [ ] Envío real, sin mandar dos veces y sin cortar un archivo a mitad de camino
- [ ] Comprobación en MIeL: la entrega figura con fecha y hora, queda en el historial, el recordatorio pasa a entregado y sale el aviso "Entrega registrada"

Se da por buena con una entrega real comprobada en MIeL por cada tipo: individual y grupal.

## Etapa 4: extras

PIN al abrir la app, Google Calendar y avisos al celular. Se definen al llegar.
