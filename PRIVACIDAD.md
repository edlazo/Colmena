# Privacidad

Última actualización: 1/12/2026

Colmena es una app de escritorio. No tiene servidor propio: los autores no reciben, ven ni guardan tus credenciales ni tus datos, y la app no tiene publicidad, estadísticas de uso ni seguimiento.

## Qué guarda, y dónde

Todo queda en tu PC, en la carpeta de datos de la app de tu usuario de Windows:

- **Encriptado:** tus credenciales de MIeL, la sesión, la conexión con Google (si la usás) y la base con tus materias, mensajes de docentes, publicaciones de los foros, prácticas y recordatorios. Solo lo abre tu usuario de Windows.
- **Sin encriptar:** el material de las materias que seguís (carpeta `material`) y preferencias como el modo claro u oscuro.

De una entrega grupal guarda el nombre del grupo, no sus integrantes.

## Con quién se comunica

| Con quién | Qué manda | Cuándo |
| --- | --- | --- |
| MIeL | Tus credenciales, para iniciar sesión, y las entregas que confirmás | Mientras la app está abierta |
| GitHub | El pedido de buscar y bajar versiones nuevas, sin datos tuyos (como en cualquier pedido, ve tu dirección IP) | Al abrir la app y una vez por día |
| Google | Las entregas que confirmaste como recordatorio: título, fecha, materia y formato | Solo si conectás Google Calendar |

## Google Calendar

Es opcional y se conecta desde Cuenta. La [política de privacidad de Google Calendar](https://edlazo.github.io/colmena-releases/privacidad.html) está publicada aparte y dice lo mismo. Colmena pide estos permisos:

- `calendar.app.created`: crear un calendario "Colmena" y manejar sus eventos. No puede leer ni cambiar tus otros calendarios.
- `openid email`: saber el mail de la cuenta conectada, solo para mostrarlo en la app.

Lo que Colmena recibe de Google se usa solo para esa función, queda en tu PC y no se comparte, no se vende, no se usa para publicidad ni para entrenar modelos de inteligencia artificial, y ninguna persona lo lee. El uso de la información recibida de las API de Google respeta la [Política de Datos del Usuario de los Servicios de API de Google](https://developers.google.com/terms/api-services-user-data-policy), incluidos los requisitos de uso limitado.

Al desconectar, Colmena borra el calendario "Colmena", revoca el permiso y borra lo guardado. Si en ese momento no hay conexión o el permiso venció, te avisa que el calendario quedó, y podés borrarlo vos. También podés quitarle el permiso desde <https://myaccount.google.com/permissions>.

## Borrar tus datos

Al cerrar sesión, Colmena borra de la PC las credenciales, la sesión y los datos de la cuenta, incluido el material, y desconecta Google Calendar. Desinstalar la app sin cerrar sesión antes puede dejar la carpeta de datos, que podés borrar a mano.

Como los autores no tienen tus datos, no hay nada que pedirles que corrijan o borren: están en tu PC, en MIeL y, si lo conectaste, en tu cuenta de Google.

## Contacto

Consultas sobre privacidad, sin datos personales: <https://github.com/edlazo/Colmena/issues>
