// Entrada de Colmena (Rust): arma `window.app` sobre Tauri y recién después carga la misma interfaz.
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { pdfTextFiller, type PdfSinTexto } from './view/pdf-texts'
import { createTauriApi } from './view/tauri-api'

window.app = createTauriApi({ invoke, listen })
void import('./main')

/** El texto de un PDF, en un hilo aparte. Cada PDF usa uno nuevo, que se cierra al terminar. */
function extractInWorker(bytes: Uint8Array): Promise<string> {
  const worker = new Worker(new URL('./pdf-text-worker.ts', import.meta.url), { type: 'module' })
  return new Promise<string>((resolve, reject) => {
    worker.onmessage = (event: MessageEvent<{ texto?: string; error?: string }>) => {
      // PDF.js, al correr en un hilo, avisa que está listo como si fuera su propio hilo: ese aviso no es la respuesta.
      if (typeof event.data.texto === 'string') resolve(event.data.texto)
      else if (typeof event.data.error === 'string') reject(new Error(event.data.error))
    }
    worker.onerror = (event) => reject(new Error(event.message))
    worker.postMessage(bytes, [bytes.buffer])
  }).finally(() => worker.terminate())
}

// El texto de los PDF bajados, para buscar adentro: al abrir y cada vez que cambia el material.
const fillPdfTexts = pdfTextFiller({
  pending: () => invoke<PdfSinTexto[]>('material_pdf_texts_pending'),
  read: async (url) => {
    const res = await fetch(url)
    if (!res.ok) throw new Error(`El visor respondió ${res.status}`)
    return new Uint8Array(await res.arrayBuffer())
  },
  extract: extractInWorker,
  save: async (pdf, texto) => {
    await invoke('material_pdf_text_save', { comisionId: pdf.comisionId, id: pdf.id, version: pdf.version, texto })
  }
})
void listen('material:changed', () => void fillPdfTexts())
void fillPdfTexts()
