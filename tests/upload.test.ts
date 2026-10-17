import { describe, expect, it } from 'vitest'
import { buildUpload, mimeType, multipartBody } from '../src/core/miel/upload'

const bytes = (text: string) => new TextEncoder().encode(text)

describe('cuerpo de la entrega', () => {
  it('sale como lo arma Chrome: los campos en orden, el archivo al final', () => {
    const upload = buildUpload({ codPractica: '90001', observaciones: 'Va.' }, { field: 'archivo', name: 'caja.pdf', data: bytes('%PDF') }, () => 0)

    expect(upload.boundary).toBe('----WebKitFormBoundaryAAAAAAAAAAAAAAAA')
    expect(new TextDecoder().decode(multipartBody(upload))).toBe(
      [
        '------WebKitFormBoundaryAAAAAAAAAAAAAAAA',
        'Content-Disposition: form-data; name="codPractica"',
        '',
        '90001',
        '------WebKitFormBoundaryAAAAAAAAAAAAAAAA',
        'Content-Disposition: form-data; name="observaciones"',
        '',
        'Va.',
        '------WebKitFormBoundaryAAAAAAAAAAAAAAAA',
        'Content-Disposition: form-data; name="archivo"; filename="caja.pdf"',
        'Content-Type: application/pdf',
        '',
        '%PDF',
        '------WebKitFormBoundaryAAAAAAAAAAAAAAAA--',
        ''
      ].join('\r\n')
    )
  })

  it('el archivo va tal cual, byte por byte', () => {
    const data = new Uint8Array([0, 255, 13, 10, 128])
    const body = multipartBody(buildUpload({}, { field: 'archivo', name: 'a.bin', data }, () => 0.5))
    const start = body.indexOf(0)
    expect([...body.subarray(start, start + 5)]).toEqual([0, 255, 13, 10, 128])
  })

  it('el mensaje respeta los saltos de línea como CRLF, igual que un textarea', () => {
    const body = multipartBody(buildUpload({ observaciones: 'uno\ndos' }, { field: 'archivo', name: 'a.txt', data: bytes('x') }, () => 0))
    expect(new TextDecoder().decode(body)).toContain('\r\n\r\nuno\r\ndos\r\n')
  })

  it('en el nombre del archivo, las comillas y los saltos van escapados como en Chrome', () => {
    const body = multipartBody(buildUpload({}, { field: 'archivo', name: 'tp "final"\n.pdf', data: bytes('x') }, () => 0))
    expect(new TextDecoder().decode(body)).toContain('filename="tp %22final%22%0A.pdf"')
  })

  it('cada entrega lleva un separador distinto, con letras y números', () => {
    const { boundary } = buildUpload({}, { field: 'archivo', name: 'a.pdf', data: bytes('x') })
    expect(boundary).toMatch(/^----WebKitFormBoundary[A-Za-z0-9]{16}$/)
  })
})

describe('tipo del archivo', () => {
  it.each([
    ['tp.PDF', 'application/pdf'],
    ['tp.zip', 'application/x-zip-compressed'],
    ['informe.docx', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document'],
    ['foto.jpeg', 'image/jpeg'],
    ['sin-extension', 'application/octet-stream'],
    ['codigo.rs', 'application/octet-stream']
  ])('%s se manda como %s', (nombre, tipo) => {
    expect(mimeType(nombre)).toBe(tipo)
  })
})
