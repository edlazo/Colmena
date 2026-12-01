/**
 * El texto de los PDF bajados, para buscar adentro, en Colmena (Rust). En Electron lo saca el proceso principal
 * con PDF.js; en Tauri lo saca la ventana con el mismo PDF.js y se lo manda a Rust, que lo guarda.
 */

/** Un PDF bajado sin su texto, como lo manda Rust. */
export interface PdfSinTexto {
  comisionId: string
  id: string
  /** La versión bajada: Rust guarda el texto solo si sigue siendo esa. */
  version: string
  /** Dónde se lee el archivo: el protocolo del visor. */
  url: string
}

export interface PdfTextDeps {
  pending(): Promise<PdfSinTexto[]>
  read(url: string): Promise<Uint8Array>
  /** Lanza si el PDF está roto o protegido. */
  extract(bytes: Uint8Array): Promise<string>
  save(pdf: PdfSinTexto, texto: string): Promise<void>
}

/**
 * Devuelve la función que saca el texto de los PDF que no lo tienen, de a uno. Si se la llama mientras corre,
 * hace una pasada más al terminar, así un PDF recién bajado no espera al próximo aviso.
 */
export function pdfTextFiller(deps: PdfTextDeps): () => Promise<void> {
  let running: Promise<void> | null = null
  let again = false

  const pass = async (): Promise<void> => {
    for (const pdf of await deps.pending()) {
      let bytes: Uint8Array
      try {
        bytes = await deps.read(pdf.url)
      } catch {
        // Se borró o cambió mientras tanto: se intenta en la próxima pasada.
        continue
      }
      let texto = ''
      try {
        texto = await deps.extract(bytes)
      } catch {
        // Uno roto o protegido queda con el texto vacío: no aparece al buscar por su contenido, y no se reintenta.
      }
      try {
        await deps.save(pdf, texto)
      } catch (err) {
        // No frena a los que siguen: se intenta en la próxima pasada.
        console.warn('No se pudo guardar el texto de un PDF', err)
      }
    }
  }

  return () => {
    if (running) {
      again = true
      return running
    }
    running = (async () => {
      try {
        do {
          again = false
          await pass()
        } while (again)
      } catch (err) {
        console.warn('No se pudo sacar el texto de los PDF', err)
      } finally {
        running = null
      }
    })()
    return running
  }
}
