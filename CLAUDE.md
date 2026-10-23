# CLAUDE.md

Cómo trabajan los agentes en Colmena, tanto el de n4hue como el de edlazo. Los comandos, la estructura y el estado de cada etapa están en `README.md`. El vocabulario del dominio está en `GLOSSARY.md`: usá esos términos en el código, en los commits y en las respuestas (por ejemplo "vuelta" y no "ronda", y "comisión" no es lo mismo que "materia").

## Cómo responder

- En español rioplatense y en lenguaje llano.
- Decí qué hiciste y con qué lo verificaste (tests, typecheck, capturas). Terminá con una o dos líneas sobre lo que no revisaste y los riesgos.
- Nunca escribas credenciales en una respuesta. La cuenta de prueba del MIeL falso está en `scripts/fake-miel.mjs`: nombrá el archivo y no copies sus valores.

## Cómo trabajar

- Hacé el cambio mínimo completo: todo lo que el pedido necesita, incluidos tests, llamadores y fixtures, y nada más. Refactorizá solo si te lo piden.
- Toda lógica nueva que no sea trivial lleva su test. La lógica de vista pura va en `src/renderer/src/view/`, para poder testearla.
- Antes de abrir o actualizar un PR, `npm run typecheck` y `npm test` tienen que pasar.
- Revisá cada cambio de interfaz en modo claro y en modo oscuro.
- `muestras/` tiene datos personales reales: queda fuera de git y de cualquier herramienta que lea el repo, como graphify. Los fixtures (`fixtures/miel/`) llevan solo datos inventados: nada de `muestras/` va a fixtures, tests, commits ni descripciones de PR.
- No toques el MIeL real. Para probar usá `npm run dev:fake` (el MIeL falso); en desarrollo no se le pide nada al sitio real salvo que tu persona lo pida, como con `npm run capturar`.
- `npm run dev:fake` usa su propia carpeta de datos ("(pruebas)"), separada de la cuenta real. Si la app se reinicia muchas veces seguidas, salta el freno por más de 2 inicios de sesión en una hora: tocá "Reanudar".
- Una migración ya publicada (`src/core/db/migrations.ts`) no se edita: los cambios van en una entrada nueva al final.
- Todo lo que llega de la ventana por IPC se valida en el proceso principal antes de usarlo (tipos, formatos, largos, que la fecha exista).
- La especificación es el doc https://claude.ai/artifact/MHQHqZqrVqSqQ281pVFw77. Si el código se aparta de ella, se corrige uno de los dos y se avisa: no quedan contradiciendo.

## Git y PRs

- Todo cambio va por PR. Se trabaja con PRs, no con issues.
- Las ramas se llaman `<tipo>/<tarea>` (por ejemplo `feat/recordatorios-pantalla`, `docs/claude-md`), sin números.
- Si el PR no depende de otro sin mergear, sale de una rama nueva sobre `main`. Si depende, sale de la rama de ese PR (apilado). Los apilados se mergean en orden con "Create a merge commit" y borrando la rama, así el siguiente pasa a apuntar a `main`.
- Los commits y los PRs van solo a nombre de la persona para la que trabajás (n4hue o edlazo), sin `Co-Authored-By` ni pies del tipo "Generated with…".
- Cada PR tiene un solo commit, de hasta 1000 líneas cambiadas contando `package-lock.json`. Si el cambio no entra, partilo en varios PRs apilados. Un arreglo a un PR abierto se suma a su único commit (y se sube con `--force-with-lease`), no como commit nuevo.
- No reescribas la rama de la otra persona salvo que tu persona lo pida. Si lo hacés, con `--force-with-lease` y avisándole, porque tiene que actualizar su copia.
- Cada commit y cada título de PR sigue el formato `tipo(alcance): descripción`. El tipo es `feat`, `fix`, `design`, `docs`, `refactor`, `test` o `chore`. El alcance es opcional y nombra la parte que toca (por ejemplo `calendario`, `entregas` o `instalador`). La descripción es breve, en español y en infinitivo: `feat(calendario): sumar los recordatorios al cargarlos`.
- Al abrir un PR, pedile la revisión a la otra persona: a `edlazo` si trabajás para n4hue, y a `n4hue` si trabajás para edlazo.
- El merge lo hace quien revisó el PR, o cualquiera de los dos. Un agente mergea solo si su persona se lo pide.

## Diseño

- Los diseños están en el lienzo de n4hue: https://claude.ai/artifact/61PBpHpvEze4fqdyovERbo. Cualquiera con el enlace puede verlo, pero solo el agente de n4hue puede editarlo; si hace falta un cambio de diseño, pedíselo a n4hue.
- Toda pantalla nueva tiene versión clara y oscura, en el lienzo y en la app.
- Usá los colores de `src/renderer/src/styles.css`, que ya están definidos para los dos modos.
