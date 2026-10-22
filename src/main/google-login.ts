import { randomBytes } from 'node:crypto'
import { createServer, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { authUrl, pkce, type GoogleAuth, type GoogleClient } from '../core/calendar/google-auth'

/** Si en este tiempo no se autoriza en el navegador, se deja de esperar. */
const WAIT_MS = 5 * 60_000

const page = (title: string, text: string) =>
  `<!doctype html><html lang="es"><meta charset="utf-8"><title>${title}</title>` +
  `<body style="font-family:Roboto,'Segoe UI',system-ui,sans-serif;max-width:480px;margin:64px auto;padding:0 16px">` +
  `<h1 style="font-size:22px">${title}</h1><p>${text}</p></body></html>`

/**
 * Conectar la cuenta de Google: abre el navegador para autorizar y espera la respuesta en un
 * puerto de la propia PC (127.0.0.1), como pide Google para las apps de escritorio. Con PKCE, el
 * código que llega solo sirve con la clave que quedó en la app.
 */
export async function googleLogin(
  client: GoogleClient,
  auth: GoogleAuth,
  openExternal: (url: string) => Promise<void>,
  signal: AbortSignal
): Promise<void> {
  const { verifier, challenge } = pkce()
  const state = randomBytes(16).toString('hex')
  const server = createServer()
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', resolve)
  })
  const redirectUri = `http://127.0.0.1:${(server.address() as AddressInfo).port}`

  try {
    const code = await waitForCode(server, redirectUri, state, signal, () => void openExternal(authUrl(client, redirectUri, challenge, state)))
    await auth.exchange(code, verifier, redirectUri)
  } finally {
    server.close()
  }
}

function waitForCode(server: Server, redirectUri: string, state: string, signal: AbortSignal, open: () => void): Promise<string> {
  return new Promise<string>((resolve, reject) => {
    const timer = setTimeout(() => finish(new Error('No se autorizó a tiempo.')), WAIT_MS)
    const onAbort = () => finish(new Error('Se canceló la conexión.'))
    signal.addEventListener('abort', onAbort)

    function finish(result: Error | string) {
      clearTimeout(timer)
      signal.removeEventListener('abort', onAbort)
      if (typeof result === 'string') resolve(result)
      else reject(result)
    }

    server.on('request', (req, res) => {
      const url = new URL(req.url ?? '/', redirectUri)
      // El navegador también pide el ícono de la pestaña: eso no es la respuesta de Google.
      if (url.pathname !== '/') {
        res.writeHead(404).end()
        return
      }
      const code = url.searchParams.get('code')
      const ok = code !== null && url.searchParams.get('state') === state
      res.writeHead(ok ? 200 : 400, { 'Content-Type': 'text/html; charset=utf-8' })
      res.end(
        ok
          ? page('Colmena quedó conectada', 'Ya podés cerrar esta pestaña y volver a Colmena: las entregas confirmadas se van a cargar en tu calendario "Colmena".')
          : page('No se conectó', 'Google no autorizó a Colmena. Podés cerrar esta pestaña y volver a intentarlo desde Cuenta.')
      )
      finish(ok ? code : new Error('Google no autorizó a Colmena.'))
    })

    if (signal.aborted) onAbort()
    else open()
  })
}
