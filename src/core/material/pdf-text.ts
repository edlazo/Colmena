import { extractText, getDocumentProxy } from 'unpdf'

/** El texto de un PDF, para la búsqueda. Lanza si el PDF está roto o protegido. */
export async function pdfText(bytes: Uint8Array): Promise<string> {
  // Una copia: PDF.js puede quedarse con el búfer que recibe.
  const pdf = await getDocumentProxy(new Uint8Array(bytes), { verbosity: 0 })
  try {
    return (await extractText(pdf, { mergePages: true })).text
  } finally {
    await pdf.loadingTask.destroy()
  }
}
