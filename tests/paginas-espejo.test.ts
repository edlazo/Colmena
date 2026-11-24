import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import {
  parseCalendar,
  parseComposeForm,
  parseDeliveryPage,
  parseForumTopics,
  parseInbox,
  parseMainPage,
  parseMaterial,
  parseMessage,
  parsePractica,
  parsePracticas,
  parseReplyForm,
  parseSentList,
  parseSentMessage,
  parseTopic,
  parseUserName
} from '../src/core/miel/pages'

// Lo que lee la app de Electron de cada página de `fixtures/miel/`. Los tests de Colmena (Rust) leen
// las mismas páginas y comparan con estos archivos. Si cambia la lectura, este test falla:
// `npx vitest run -u` los actualiza, y los tests de Rust muestran qué hay que cambiar del otro lado.
const LECTURAS: Record<string, Record<string, (html: string) => unknown>> = {
  interno: { nombre: parseUserName, comisiones: parseMainPage },
  mensajes: { bandeja: parseInbox },
  foro: { temas: parseForumTopics },
  calendario: { eventos: parseCalendar },
  practicas: { practicas: parsePracticas },
  practica: { historial: parsePractica, pagina: parseDeliveryPage },
  mensaje: { mensaje: parseMessage, respuesta: parseReplyForm },
  tema: { publicaciones: parseTopic },
  redactar: { docentes: parseComposeForm },
  enviados: { enviados: parseSentList },
  enviado: { enviado: parseSentMessage },
  archivos: { carpetas: parseMaterial }
}

it.each(Object.entries(LECTURAS))('lo que lee la app de Electron de %s', async (pagina, lecturas) => {
  const html = readFileSync(join(process.cwd(), 'fixtures', 'miel', `${pagina}.html`), 'utf8')
  const leido = Object.fromEntries(Object.entries(lecturas).map(([clave, leer]) => [clave, leer(html)]))
  await expect(`${JSON.stringify(leido, null, 2)}\n`).toMatchFileSnapshot(`../fixtures/espejo/paginas/${pagina}.json`)
})
