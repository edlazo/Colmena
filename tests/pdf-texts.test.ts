import { describe, expect, it, vi } from 'vitest'
import { pdfTextFiller, type PdfSinTexto } from '../src/renderer/src/view/pdf-texts'

const pdf = (id: string): PdfSinTexto => ({
  comisionId: '1001',
  id,
  version: '2026-08-10|1024',
  url: `http://colmena-material.localhost/archivo/1001/${id}`
})

/** Una Colmena de mentira: los PDF sin texto, lo que se lee y lo que se guarda. */
function setup(pending: PdfSinTexto[][]) {
  const saved: string[] = []
  const read: string[] = []
  const broken = new Set<string>()
  const gone = new Set<string>()
  const rejected = new Set<string>()
  let release = () => {}
  let held: Promise<void> | null = null
  const fill = pdfTextFiller({
    pending: async () => pending.shift() ?? [],
    read: async (url) => {
      read.push(url)
      if (held) await held
      if (gone.has(url)) throw new Error('El visor respondió 404')
      return new TextEncoder().encode(url)
    },
    extract: async (bytes) => {
      const url = new TextDecoder().decode(bytes)
      if (broken.has(url)) throw new Error('Invalid PDF structure.')
      return `texto de ${url.split('/').at(-1)}`
    },
    save: async (p, texto) => {
      if (rejected.has(p.id)) throw new Error('Texto inválido')
      saved.push(`${p.id}: ${texto}`)
    }
  })
  const hold = () => {
    held = new Promise((resolve) => (release = resolve))
  }
  return { fill, saved, read, broken, gone, rejected, hold, release: () => release() }
}

describe('texto de los PDF desde la ventana', () => {
  it('saca el texto de cada PDF sin texto y se lo manda a Rust', async () => {
    const s = setup([[pdf('1'), pdf('3')]])

    await s.fill()

    expect(s.saved).toEqual(['1: texto de 1', '3: texto de 3'])
  })

  it('uno roto o protegido se guarda vacío, para no volver a intentarlo', async () => {
    const s = setup([[pdf('1'), pdf('3')]])
    s.broken.add(pdf('1').url)

    await s.fill()

    expect(s.saved).toEqual(['1: ', '3: texto de 3'])
  })

  it('uno que ya no se puede leer no se guarda: se intenta en la próxima pasada', async () => {
    const s = setup([[pdf('1'), pdf('3')]])
    s.gone.add(pdf('1').url)

    await s.fill()

    expect(s.saved).toEqual(['3: texto de 3'])
  })

  it('uno que no se puede guardar no frena a los que siguen', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const s = setup([[pdf('1'), pdf('3')]])
    s.rejected.add('1')

    await s.fill()

    expect(s.saved).toEqual(['3: texto de 3'])
    expect(warn).toHaveBeenCalledOnce()
    warn.mockRestore()
  })

  it('si cambia el material mientras saca textos, hace una pasada más al terminar y no dos a la vez', async () => {
    const s = setup([[pdf('1')], [pdf('2')], [pdf('4')]])
    s.hold()

    const first = s.fill()
    const second = s.fill()
    const third = s.fill()
    s.release()
    await Promise.all([first, second, third])

    expect(s.saved).toEqual(['1: texto de 1', '2: texto de 2'])
    expect(s.read).toEqual([pdf('1').url, pdf('2').url])
  })
})
