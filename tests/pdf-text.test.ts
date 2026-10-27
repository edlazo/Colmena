import { describe, expect, it } from 'vitest'
import { pdfText } from '../src/core/material/pdf-text'

/** Un PDF de una página por cada texto, con Helvetica. */
function pdf(...pages: string[]): Uint8Array {
  const objects = ['<< /Type /Catalog /Pages 2 0 R >>', '', '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>']
  const kids: string[] = []
  for (const text of pages) {
    const stream = `BT /F1 16 Tf 72 720 Td (${text}) Tj ET`
    objects.push(`<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`)
    objects.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents ${objects.length} 0 R /Resources << /Font << /F1 3 0 R >> >> >>`)
    kids.push(`${objects.length} 0 R`)
  }
  objects[1] = `<< /Type /Pages /Kids [${kids.join(' ')}] /Count ${kids.length} >>`
  let out = '%PDF-1.4\n'
  const offsets = objects.map((body, i) => {
    const offset = out.length
    out += `${i + 1} 0 obj\n${body}\nendobj\n`
    return offset
  })
  const xref = out.length
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${offsets.map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}`
  out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`
  return new TextEncoder().encode(out)
}

describe('pdfText', () => {
  it('saca el texto de todas las páginas', async () => {
    const text = await pdfText(pdf('Teorema de Pitagoras', 'Producto escalar'))

    expect(text).toContain('Teorema de Pitagoras')
    expect(text).toContain('Producto escalar')
  })

  it('no toca los bytes que recibe', async () => {
    const bytes = pdf('Guia 1')
    const copy = bytes.slice()

    await pdfText(bytes)

    expect(bytes).toEqual(copy)
  })

  it('un PDF roto lanza', async () => {
    await expect(pdfText(new TextEncoder().encode('no es un PDF'))).rejects.toThrow()
  })
})
