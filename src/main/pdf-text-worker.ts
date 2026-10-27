import { readFile } from 'node:fs/promises'
import { parentPort, workerData } from 'node:worker_threads'
import { pdfText } from '../core/material/pdf-text'

// Corre en su propio hilo (ver `pdfTextInWorker`). Si falla, el hilo termina con el error y lo recibe el principal.
void readFile(workerData as string)
  .then(pdfText)
  .then((text) => parentPort?.postMessage(text))
