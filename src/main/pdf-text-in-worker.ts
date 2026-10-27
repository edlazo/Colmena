import createWorker from './pdf-text-worker?nodeWorker'

/** Si un PDF tarda más que esto, se deja sin texto: uno que cuelgue al lector no traba la bajada. */
const LIMIT_MS = 60_000

/**
 * El texto de un PDF bajado, sacado en un hilo aparte: con uno grande, PDF.js tarda segundos y en el
 * proceso principal trabaría la ventana. Un hilo por PDF: se crea, lo lee y termina.
 */
export function pdfTextInWorker(path: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const worker = createWorker({ workerData: path })
    const timer = setTimeout(() => void worker.terminate(), LIMIT_MS)
    worker.once('message', (text: string) => resolve(text))
    worker.once('error', reject)
    // Sin texto antes de terminar: se cortó por tiempo. Si ya llegó, esto no cambia nada.
    worker.once('exit', () => {
      clearTimeout(timer)
      reject(new Error('El PDF tardó demasiado en leerse'))
    })
  })
}
