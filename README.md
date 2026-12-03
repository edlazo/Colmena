# Colmena

App de escritorio para MIeL, en Rust con Tauri desde la versión 0.3.0. Hasta la 0.2.9 fue de Electron + TypeScript: ver [Migración a Rust](#migración-a-rust). Especificación: <https://claude.ai/artifact/MHQHqZqrVqSqQ281pVFw77>

Colmena es un proyecto independiente de estudiantes. No es una app oficial: no está desarrollada, avalada ni mantenida por la Universidad Nacional de La Matanza ni por los responsables de MIeL, y los nombres son de sus dueños.

**Descargar:** la última versión es la `rust-v…` más nueva de las [releases de este repositorio](https://github.com/edlazo/Colmena/releases). Las de Electron, hasta la 0.2.9, siguen en [colmena-releases](https://github.com/edlazo/colmena-releases/releases).

## Comandos

| Comando | Qué hace |
| --- | --- |
| `npm install` | Instala dependencias y descarga Electron |
| `npm run dev:fake` | Abre la app contra un MIeL falso local (no toca el sitio real) |
| `npm run dev` | Abre la app contra el MIeL real; solo sincroniza con el botón "Sincronizar ahora" |
| `npm run dev:auto` | Igual, con la sincronización automática prendida |
| `npm run capturar` | Guarda páginas reales de MIeL en `muestras/` (fuera de git) para escribir la lectura |
| `npm test` | Tests de la lógica |
| `npm run build` | Chequeo de tipos y build de producción en `out/` |
| `npm run instalador` | Arma el instalador de Windows en `dist/` (`Colmena Setup <versión>.exe`). La primera vez necesita internet: baja de GitHub NSIS y las herramientas para el ícono del .exe |
| `npm run publicar` | Arma el instalador y lo publica como release en `edlazo/colmena-releases`, de donde lo bajan las apps instaladas (ver abajo) |

El MIeL falso (`scripts/fake-miel.mjs`) define ahí mismo su cuenta de prueba y guarda sus datos en una carpeta aparte (`… (pruebas)`), sin mezclarse con la cuenta real.

## Publicar una versión

Las apps de Electron instaladas buscan versiones nuevas en [edlazo/colmena-releases](https://github.com/edlazo/colmena-releases), un repositorio aparte que tiene solo los instaladores. Sigue ahí porque esas apps no miran otro lugar.

1. Subir `version` en `package.json` (por ejemplo de `0.2.0` a `0.2.1`). Una app solo se actualiza a una versión más alta que la suya.
2. Con un token de GitHub que pueda escribir en `colmena-releases` en la variable `GH_TOKEN`, correr `npm run publicar`. Crea la release como borrador, sube el instalador, su `.blockmap` y `latest.yml` (lo que leen las apps para saber cuál es la última) y recién al final la publica. Si se corta a la mitad, la release queda como borrador, las apps no la ven, y alcanza con volver a correrlo.
3. Las apps instaladas la encuentran al abrirse o en su búsqueda diaria, la bajan solas y avisan que está lista.

Quien tenga una versión de antes de las actualizaciones (la 0.1.0) instala a mano la primera que las trae; de ahí en adelante se actualiza sola.

## Estructura

- `src/core/`: la lógica. Es la única parte que habla con MIeL y no depende de Electron.
- `src/main/`: proceso principal de Electron: ventana, archivos encriptados y peticiones con el motor de Chrome.
- `src/preload/`: puente entre la interfaz y la lógica (`window.app`).
- `src/renderer/`: la interfaz (React). Nunca se conecta a MIeL.
- `src/shared/`: tipos compartidos entre interfaz y lógica.
- `fixtures/miel/`: páginas con la estructura de MIeL y datos inventados, para los tests y el MIeL falso.

## Licencia, privacidad y colaboración

El código tiene [licencia MIT](LICENSE). Qué datos usa la app está en [PRIVACIDAD.md](PRIVACIDAD.md); cómo avisar de una falla de seguridad, en [SECURITY.md](SECURITY.md), y cómo colaborar, en [CONTRIBUTING.md](CONTRIBUTING.md).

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

- [x] Instalador de Windows (`npm run instalador`), con asistente: licencia (`build/licencia.txt`), carpeta de instalación, tareas adicionales (acceso en el escritorio e iniciar con Windows) y resumen antes de instalar. El acceso del menú Inicio va en la carpeta "Colmena". Las pantallas están en `build/installer.nsh`; las actualizaciones las saltean y respetan lo elegido la primera vez. Junto al ejecutable va `LICENCIAS-DE-TERCEROS.txt`, que arma `scripts/licencias.mjs` (también en la de Rust que se publica)
- [x] Publicar cada versión como release de GitHub, en un repositorio aparte
- [x] Búsqueda automática al abrir la app y una vez por día, con la descarga en segundo plano
- [x] Botón "Actualizar" en la barra de arriba y aviso de Windows cuando hay una versión lista; si nadie lo toca, se instala al salir de la app
- [x] En Cuenta, la versión instalada y "Buscar actualizaciones"
- [x] Que actualizar conserve los datos, la sesión y los recordatorios (que nunca pase durante una entrega va con las entregas, en la etapa 3)
- [x] Sacar de la ventana "Actualizar ahora" y "Detener todo" (también de la franja del freno): la sincronización y el freno son automáticos, y "Detener todo" queda en el menú del ícono junto al reloj. En `npm run dev`, que sincroniza con el botón, queda "Sincronizar ahora"

Se da por buena cuando una versión publicada llega sola a una PC con la app instalada y se instala con el botón, sin perder datos ni la sesión. Dada por buena el 15/10/2026: la 0.2.1 llegó sola a la 0.2.0 y se instaló conservando todo.

## Etapa 3: entregas

Ninguna entrega sale sin confirmación: en MIeL una entrega no se puede borrar ni reemplazar.

- [x] Elegir qué entregar: botón "Entregar" desde una práctica o un recordatorio enlazado, o arrastrando el archivo
- [x] Revisar antes de enviar: el archivo (que no esté vacío y pese menos de 40 MB) y la práctica (si ya tiene una entrega y si es grupal)
- [x] Confirmación con materia, práctica, docente destinatario, grupo, archivo y mensaje, y una cuenta regresiva de 10 segundos con "Deshacer" (se cancela si se cierra la app o salta el freno)
- [x] Modo simulación: todos los pasos menos el envío
- [x] Envío real, sin mandar dos veces y sin cortar un archivo a mitad de camino. El modo simulación queda como interruptor en Cuenta, prendido de entrada
- [x] Que una actualización nunca se instale durante una entrega (cuenta regresiva o envío en curso)
- [x] Comprobación en MIeL: la entrega figura con fecha y hora, queda en el historial, el recordatorio pasa a entregado y sale el aviso "Entrega registrada"
- [x] Una entrega que no se pudo confirmar se sigue buscando después de cada vuelta, hasta 3 días: si aparece, sale el aviso "Entrega registrada"

Se da por buena con una entrega real comprobada en MIeL por cada tipo: individual y grupal. Mientras tanto queda por verificar: desde la 0.2.3 "Entregar" está en la app instalada (la usan solo personas del equipo), con el modo simulación prendido de entrada.

## Etapa 4: Google Calendar

Las entregas que se acercan avisan en el celular aunque la PC esté apagada, por Google Calendar y sin servidor propio. Los avisos de novedades con la PC apagada quedan para más adelante, con una app de Android que solo avisa (ver la especificación).

- [x] Google Calendar: un calendario "Colmena" con un evento por entrega confirmada y alarmas a 3 días, 1 día y 3 horas. El evento se actualiza si cambia la fecha y se borra si la entrega ya figura. Las fechas por verificar no van. Se conecta y se desconecta desde Cuenta, con el permiso `calendar.app.created` más `openid email` (para mostrar qué cuenta se conectó) y el proyecto de Google Cloud en producción (en pruebas la autorización vence a los 7 días)

Se da por buena cuando, con la PC apagada, una entrega cargada avisa en el celular desde Calendar. Dada por buena el 24/10/2026 con la 0.2.4.

## Etapa 5: material

El material de las materias que se siguen queda en la PC, igual que en MIeL, y se puede abrir y buscar sin entrar a MIeL.

- [x] Lista del material de cada materia seguida (carpetas, secciones, archivos, links y videos), leída una vez por día en la vuelta
- [x] Bajada a la carpeta `material` de los datos de la app. La primera de cada materia va de una vez, aparte de las vueltas y con su propio tope en el freno (500 por día); después, lo nuevo y lo que cambió se baja dentro de la vuelta, sin pasar el límite de la vuelta ni del día. Hasta 3 intentos por archivo, y "Bajar ahora" lo intenta igual. Se borra lo que desaparece de MIeL; cerrar sesión borra todo
- [x] Aviso "Material cargado" cuando termina la primera bajada de cada materia
- [x] Solapa Material en cada materia, con el estado de cada archivo y "sin ver". Los PDF y las imágenes se ven en un visor que ocupa todo el contenido; Word, PowerPoint, Excel y ZIP se abren con su programa de Windows, marcados como venidos de internet; cualquier otro tipo solo se muestra en su carpeta; los links y videos, en el navegador
- [x] Sección Material: búsqueda en todas las materias, también en el texto de los PDF, filtros (tipo, obligatoria, fecha de subida y sin ver), progreso de la bajada y espacio que ocupa cada materia

Se da por buena cuando la app tiene todo el material de las materias que se siguen, igual que en MIeL, y avisa cuando termina de bajar el de cada materia. Dada por buena el 27/10/2026 con la 0.2.5.

## Etapa 6: mensajes

Responder mensajes y escribirles a los docentes de una materia sin entrar a MIeL. En MIeL un mensaje enviado no se puede borrar ni corregir: nada sale sin confirmación y nada sale dos veces.

- [ ] Responder un mensaje recibido, a quien lo escribió, desde el mensaje abierto
- [ ] Redactar un mensaje nuevo desde la solapa Mensajes de una materia seguida, con asunto, a un docente o a todos los docentes. Nunca a compañeros ni a toda la comisión. Solo texto, sin adjuntos
- [ ] Confirmación antes de enviar, con la materia, los destinatarios y el texto. Mientras sale no se puede volver a mandar, la sesión se recupera antes de mandar y no después, y una actualización no se instala en el medio
- [ ] Comprobación en la bandeja de enviados de MIeL: al terminar y, si MIeL no respondió, antes de dejar intentarlo de nuevo
- [ ] De la lista de destinatarios de MIeL, que trae a toda la comisión, la app lee y guarda solo a los docentes

Se da por buena cuando una respuesta y un mensaje nuevo mandados desde la app figuran en la bandeja de enviados de MIeL, una sola vez y con su texto.

## Migración a Rust

La app pasa de Electron a Rust con [Tauri](https://tauri.app), por partes. La interfaz React de `src/renderer` y `styles.css` se reusan; lo que pasa a Rust es la lógica (`src/core`), el proceso principal (`src/main`), la bandeja, las notificaciones y las actualizaciones.

Mientras dura, **Colmena (Rust)** se publica al lado de la de Electron, como otra app: su propia carpeta de datos (`Colmena (Rust)`), su identificador (`ar.colmena.rust`; el de la que reemplaza a la de Electron es `ar.colmena.escritorio`) y su canal de versiones. Para no duplicar pedidos ni inicios de sesión en MIeL, no le pide nada al MIeL real hasta el cambio final: o lee los datos de la Colmena de Electron sin escribir en su carpeta (modo espejo), o habla con el MIeL falso.

### Entorno

Node, Rust, gh, CMake, NASM y libclang viven en `.herramientas/` (fuera de git), sin instalarse en la PC. En la PC hacen falta las Build Tools de Visual Studio 2022 con el paquete de C++ y WebView2, que ya trae Windows 11. Para armar `.herramientas/`: Node descomprimido en `node/`, gh en `gh/`, CMake en `cmake/`, NASM en `nasm/`, solo `bin/libclang.dll` del paquete de LLVM para Windows en `llvm/bin/` (CMake, NASM y libclang los usa wreq para compilar BoringSSL), y Rust con `rustup-init` y las variables `RUSTUP_HOME` y `CARGO_HOME` apuntando a `rustup/` y `cargo/`. En cada terminal se activa con:

```powershell
. .\scripts\entorno.ps1
```

| Comando | Qué hace |
| --- | --- |
| `npm run dev:rust` | Abre Colmena (Rust) en desarrollo contra el MIeL falso, con su propia sesión, freno y base en "Colmena (Rust) (pruebas)" (modo pruebas) |
| `npx tauri dev` | Abre Colmena (Rust) en desarrollo en modo espejo, con los datos de `npm run dev:fake` |
| `npm run dev:actualizaciones` | Como `npm run dev:rust`, con un servidor de versiones falso (`scripts/fake-actualizaciones.mjs`) que anuncia una versión nueva firmada con una clave de prueba: se ve buscar, bajar y "Actualizar". En desarrollo, sin él, las actualizaciones están apagadas |
| `npm run test:rust` | Tests de la parte en Rust |
| `npm run instalador:rust` | Arma el instalador de Colmena (Rust) en `src-tauri/target/release/bundle/nsis/` |
| `npm run instalador:relevo` | Arma la última versión de Electron: la puerta, con el instalador de la Colmena de Rust adentro. Se publica con `npm run publicar -- --relevo` |
| `npm run instalador:real` | Arma el instalador de la Colmena de Rust que reemplaza a la de Electron: se llama Colmena y prende el modo real (`src-tauri/tauri.real.conf.json`), con el cliente de Google de `.env.local`. Armarlo no le pide nada a MIeL; instalarlo y abrirlo, sí |
| `npm run publicar:rust` | Publica la versión de `src-tauri/tauri.conf.json`, con el modo real, en su canal de versiones, firmada (ver abajo) |

- `src-tauri/`: la app de Tauri. Cada método de `window.app` llama al comando de Rust de su canal (`auth:getState` → `auth_get_state`) y cada aviso llega como evento con el nombre del canal (`src/renderer/src/view/tauri-api.ts`). Una parte pasa a Rust implementando sus comandos; lo que todavía no está, la interfaz lo recibe como error.

### Publicar una versión de Colmena (Rust)

Va en las [releases de este repositorio](https://github.com/edlazo/Colmena/releases), como prerelease `rust-v…`: desde el cambio es la versión para todos, y las de Electron siguen en colmena-releases. El tag queda en el commit del que se armó, que tiene que estar subido. Las apps del modo real leen el `latest.json` de la release fija `colmena`. Las de modo espejo miran otra, `rust`, donde no se publica nada: así ninguna se actualiza sola al modo real.

1. Subir `version` en `src-tauri/tauri.conf.json`.
2. Con un token que pueda escribir en `edlazo/Colmena` en `GH_TOKEN`, y sin cambios sin commitear, correr `npm run publicar:rust`. Firma el instalador con la clave de `%USERPROFILE%\.tauri\colmena-rust.key` (la pública está en `tauri.conf.json`), sube la versión como borrador, la publica y recién al final cambia el `latest.json`. Si se corta a la mitad, alcanza con volver a correrlo.

La clave privada no está en el repo: quien publique necesita una copia, y conviene guardar otra aparte. Si se pierde, las apps instaladas no aceptan más versiones y hay que volver a instalarlas a mano con una clave nueva. Tiene contraseña, que se pasa en `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` al publicar: la clave sola no alcanza para publicar versiones que acepten todas. La contraseña tampoco está en el repo, y perderla es como perder la clave.

### Partes

- [x] R0. Esqueleto: ventana con la misma interfaz, carpeta de datos propia y el modo claro u oscuro guardado
- [x] R1. Modo espejo: leer los archivos encriptados y la base de la Colmena de Electron, sin escribir en su carpeta. La sesión que se muestra es la de esa app. En desarrollo lee la carpeta de `npm run dev:fake` ("Colmena (pruebas)"), y la app instalada, la de la cuenta real ("Colmena")
- [x] R1. Panel, desde el espejo. Las consultas de Rust usan el esquema de `fixtures/espejo/esquema.sql`, que `tests/esquema-espejo.test.ts` mantiene igual al de las migraciones. `tests/consultas-espejo.test.ts` guarda en `fixtures/espejo/consultas/` lo que devuelve la app de Electron del panel, las materias, los recordatorios y las notificaciones con la base inventada de `fixtures/espejo/datos.sql`, y los tests de Rust comparan contra eso
- [x] R1. Materias (la lista y el detalle), desde el espejo
- [x] R1. Recordatorios y notificaciones de la ventana (el historial y cuántas hay sin leer), desde el espejo
- [ ] R1. Lo que cambia algo (confirmar, seguir una materia, abrir en MIeL) avisa que se hace en la Colmena de Electron
- [x] R1. Avisar a la interfaz cuando cambian los datos de la Colmena de Electron: se miran `datos.db` y `credenciales.bin` cada 2 segundos
- [x] R2. Sesión con MIeL, solo contra el MIeL falso: los pedidos salen con wreq, que imita la huella TLS y HTTP/2 de Chrome (perfil Chrome 149 de wreq-util), con las cabeceras de Chrome de esa misma versión. Cookies en memoria, página abierta, redirecciones y tiempos de espera
- [x] R2. Guardar las cookies para la próxima vez que se abra la app, protegidas por Windows (DPAPI), como los archivos de Colmena (Rust) que tienen que quedar en secreto
- [x] R2. Lectura de las páginas de MIeL, con los fixtures de `fixtures/miel/`. `tests/paginas-espejo.test.ts` guarda en `fixtures/espejo/paginas/` lo que lee la app de Electron de cada página, y los tests de Rust comparan contra eso
  - [x] Página principal, bandeja de entrada, temas del foro y calendario
  - [x] Prácticas, detalle de una práctica, formulario de entrega, mensaje abierto y publicaciones de un tema
  - [x] Enviados, responder, redactar y material
- [x] R2. Inicio de sesión y freno: el freno de emergencia, la sesión con el freno en el medio y el registro de pedidos, el ingreso, las credenciales, la base propia y el servicio de sesión. Con `npm run dev:rust` la ventana entra al MIeL falso; el modo pruebas solo existe en desarrollo y solo acepta un MIeL en la misma PC
- [x] R2. Vuelta, horarios y sincronización: el guardado de lo que se lee (comparado con Electron con el escenario de `fixtures/espejo/guardado/`), las páginas que lee la vuelta, la vuelta, los horarios y el ciclo de vueltas. Con `npm run dev:rust` sincroniza sola contra el MIeL falso
- [x] R2. Notificaciones de Windows y bandeja: qué avisar y el historial (como `Notifier`), los avisos de Windows y en la app, y el ícono junto al reloj con "Detener todo". Por ahora solo en el modo pruebas: cerrar la ventana la esconde y se sale desde la bandeja
- [x] R2. Recordatorios: los plazos que se encuentran en lo que se lee de MIeL, lo que hace la persona desde el panel y la pantalla de recordatorios, y la revisión después de cada vuelta. Por ahora solo en el modo pruebas
- [x] R2. Entregas: el formulario de la práctica, el envío del archivo como lo manda Chrome, la comprobación en MIeL, el modo simulación y las entregas sin confirmar que se siguen buscando en cada vuelta. El archivo llega entero desde la ventana, que en Tauri no ve rutas. Por ahora solo en el modo pruebas
- [x] R2. Material: la bajada (la primera de cada materia aparte de las vueltas, lo nuevo dentro de cada vuelta y "Bajar ahora"), el aviso "Material cargado", la pestaña y la sección Material con la búsqueda, y abrirlo en el visor, en Windows o en el navegador. El texto de los PDF lo saca la ventana con PDF.js y lo guarda Rust. Por ahora solo en el modo pruebas
- [x] R2. Google Calendar: conectar la cuenta desde el navegador (PKCE, con la respuesta en un puerto de esta PC), el calendario "Colmena" con un evento por entrega confirmada que se carga después de cada vuelta y cuando cambia un recordatorio, y desconectar borrando el calendario. Por ahora solo en el modo pruebas, contra el Google falso (`scripts/fake-google.mjs`, que abre `npm run dev:rust`): hasta el cambio final no le habla al Google real
- [x] R2. Seguir o dejar de seguir una materia y abrir en el navegador las páginas de MIeL ("Ver en MIeL"). Por ahora solo en el modo pruebas
- [x] R3. Arranque: abrir Colmena de nuevo muestra la ventana que ya corre, y con `--oculta` (al iniciar con Windows) abre junto al reloj. En modo espejo, que no tiene bandeja, la ventana se muestra siempre
- [x] R3. Mudanza: copiar los datos de la Colmena de Electron (base, credenciales, sesión, freno, Google, material, modo simulación y tema) sin escribir en su carpeta y solo con ella cerrada, y dar el recorrido por visto. Por ahora se prueba con `COLMENA_MUDAR=si` y `npm run dev:rust`, que copia los datos de `npm run dev:fake` si Colmena (Rust) todavía no tiene los suyos
- [x] R3. Instalador con el asistente de la de Electron: licencia, carpeta, carpeta del menú Inicio, tareas adicionales (acceso en el escritorio e iniciar con Windows) y resumen. Las pantallas están en `src-tauri/instalador.nsh`; las actualizaciones las saltean y respetan lo elegido la primera vez
- [x] R3. Actualizaciones con el actualizador de Tauri: las mismas que en Electron (buscar al abrir y una vez por día, bajar en segundo plano, "Actualizar" y la instalación al salir, nunca durante una entrega), solo con versiones firmadas con la clave de Colmena (Rust). Se prueban con `npm run dev:actualizaciones`. Probada el 3/12/2026: la 0.3.1 le llegó sola a una PC con la 0.3.0 y se instaló con el botón, sin perder datos ni la sesión
- [x] R3. Modo real: los dos MIeL y Google, con los datos copiados de la Colmena de Electron. No se abre con esa app abierta y, si se abre después, se detiene. Existe solo en una versión release armada a propósito: `npm run instalador:real`, y la que publica `npm run publicar:rust`. `npm run instalador:rust` no lo prende, y sin él la app no trae ni la dirección de MIeL. Probado contra los sitios reales el 2/12/2026, en una PC y con una vuelta en modo simulación
- [x] R3. Cambio: la última versión de Electron instala Colmena (Rust), que copia los datos y recién ahí habla con el MIeL real. Está escrita (`src/main/relevo.ts`): instala la de Rust en silencio, respetando el inicio con Windows y el acceso del escritorio, la abre, saca los suyos y queda de puerta: si se la vuelve a abrir, abre la de Rust y busca versiones de Electron. Publicada el 2/12/2026: Electron 0.2.9, con Colmena (Rust) 0.3.0 adentro

### El cambio, paso a paso

Cada paso lo hace una persona, y recién cuando el anterior está bien. Se hicieron todos el 2/12/2026:

1. Cambiar la clave de firma por una con contraseña (ver "Publicar una versión de Colmena (Rust)"). Al publicar va en `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, y `publicar:rust` revisa que sea la de la clave antes de crear la release.
2. Poner en `src-tauri/tauri.conf.json` una versión más alta que la última de Electron.
3. Probar el modo real en una sola PC, con la Colmena de Electron cerrada y sin iniciar con Windows: `npm run instalador:real`, instalarla y mirar una vuelta con el modo simulación prendido.
4. Publicar la de Rust con `npm run publicar:rust`: desde ahí las de Rust se actualizan solas, y todavía no la tiene nadie más.
5. Subir `version` en `package.json` y publicar la puerta con `npm run publicar -- --relevo`. Las apps instaladas la bajan solas.

Para volver atrás, publicar una versión común más alta (`npm run publicar`). Le llega sola solo a quien todavía no abrió la puerta. Al que ya se mudó no, porque la puerta se quedó sin inicio con Windows y sin accesos, y nada la abre:

- Si la de Rust abre, el problema se arregla publicando otra versión de la de Rust, que se actualiza sola.
- Si no abre, hay que desinstalarla e instalar a mano la versión común, que vuelve a poner los accesos y el inicio con Windows. Queda con los datos que tenía la de Electron: lo que se haya hecho en la de Rust no vuelve.
