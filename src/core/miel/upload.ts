/**
 * El cuerpo `multipart/form-data` de una entrega, armado como lo arma Chrome al enviar el
 * formulario "Nueva entrega" de MIeL: los campos en el orden de la página y el archivo al final.
 */

export interface UploadFile {
  /** El `name` del campo del archivo en el formulario. */
  field: string
  /** El nombre con el que llega a MIeL. */
  name: string
  data: Uint8Array
}

export interface Upload {
  boundary: string
  /** En el orden en que están en el formulario. */
  fields: Record<string, string>
  file: UploadFile
}

const BOUNDARY_CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789'

/** `random` elige las 16 letras del separador; en los tests, una fija. */
export function buildUpload(fields: Record<string, string>, file: UploadFile, random: () => number = Math.random): Upload {
  let tail = ''
  for (let i = 0; i < 16; i++) tail += BOUNDARY_CHARS[Math.floor(random() * BOUNDARY_CHARS.length)]
  return { boundary: `----WebKitFormBoundary${tail}`, fields, file }
}

export function multipartBody({ boundary, fields, file }: Upload): Uint8Array {
  const encoder = new TextEncoder()
  const parts: Uint8Array[] = []
  for (const [name, value] of Object.entries(fields)) {
    // Un textarea manda sus saltos de línea como CRLF.
    const text = value.replace(/\r?\n/g, '\r\n')
    parts.push(encoder.encode(`--${boundary}\r\nContent-Disposition: form-data; name="${escape(name)}"\r\n\r\n${text}\r\n`))
  }
  parts.push(
    encoder.encode(
      `--${boundary}\r\nContent-Disposition: form-data; name="${escape(file.field)}"; filename="${escape(file.name)}"\r\nContent-Type: ${mimeType(file.name)}\r\n\r\n`
    ),
    file.data,
    encoder.encode(`\r\n--${boundary}--\r\n`)
  )

  const body = new Uint8Array(parts.reduce((total, part) => total + part.length, 0))
  let offset = 0
  for (const part of parts) {
    body.set(part, offset)
    offset += part.length
  }
  return body
}

/** Chrome cambia por su código las comillas y los saltos de línea de los nombres. */
function escape(name: string): string {
  return name.replaceAll('"', '%22').replaceAll('\n', '%0A').replaceAll('\r', '%0D')
}

/** Los tipos que informa Chrome en Windows para lo que se suele entregar. El resto, como binario. */
const MIME_TYPES: Record<string, string> = {
  pdf: 'application/pdf',
  zip: 'application/x-zip-compressed',
  doc: 'application/msword',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  xls: 'application/vnd.ms-excel',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  ppt: 'application/vnd.ms-powerpoint',
  pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  txt: 'text/plain',
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg'
}

export function mimeType(nombre: string): string {
  const dot = nombre.lastIndexOf('.')
  const extension = dot === -1 ? '' : nombre.slice(dot + 1).toLowerCase()
  return MIME_TYPES[extension] ?? 'application/octet-stream'
}
