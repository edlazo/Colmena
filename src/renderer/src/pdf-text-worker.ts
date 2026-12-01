// Saca el texto de un PDF en su propio hilo, para que uno grande no trabe la ventana (como `pdf-text-worker.ts` del
// proceso principal de Electron). Recibe los bytes y devuelve el texto, o el error si el PDF está roto o protegido.
import { extractText, getDocumentProxy } from 'unpdf'

// La ventana se compila con los tipos del DOM: esto es lo que se usa del hilo.
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Uint8Array>) => void) | null
  postMessage(message: { texto: string } | { error: string }): void
}

scope.onmessage = async (event) => {
  try {
    const pdf = await getDocumentProxy(event.data, { verbosity: 0 })
    try {
      scope.postMessage({ texto: (await extractText(pdf, { mergePages: true })).text })
    } finally {
      await pdf.loadingTask.destroy()
    }
  } catch (err) {
    scope.postMessage({ error: err instanceof Error ? err.message : String(err) })
  }
}
