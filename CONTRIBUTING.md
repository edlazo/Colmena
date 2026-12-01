# Colaborar

Colmena se trabaja por pull requests. Las convenciones de código, ramas, commits y PRs están en [CLAUDE.md](CLAUDE.md) y el vocabulario, en [GLOSSARY.md](GLOSSARY.md).

- **Nada de datos reales.** Ni páginas, nombres, DNI, mensajes ni material de MIeL, en código, fixtures, capturas, commits ni descripciones. Los fixtures llevan datos inventados y `muestras/` queda fuera de git. Tampoco credenciales ni claves.
- **Nada de pruebas contra el MIeL real.** Para desarrollar está el MIeL falso (`npm run dev:fake`, y `npm run dev:rust` para la parte en Rust).
- **Los límites no se aflojan.** La frecuencia de los pedidos, el freno de emergencia y la confirmación antes de cada entrega cuidan a MIeL y a quien usa la app.
- Antes de abrir un PR tienen que pasar `npm run typecheck`, `npm test` y, si tocaste Rust, `npm run test:rust`.
- No copies código, imágenes ni textos de terceros sin una licencia compatible con MIT. Lo que aportás queda bajo la [licencia MIT](LICENSE) del proyecto.

Las fallas de seguridad van por privado: ver [SECURITY.md](SECURITY.md).
