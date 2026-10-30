import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import {
  parseCalendar,
  parseForumTopics,
  parseInbox,
  parseMainPage,
  parseMaterial,
  parseDeliveryForm,
  parseComposeForm,
  parseMessage,
  parsePractica,
  parsePracticas,
  parseReplyForm,
  parseSentList,
  parseSentMessage,
  parseTopic,
  parseUserName
} from '../src/core/miel/pages'

/**
 * Lee las páginas reales capturadas con `npm run capturar`. La carpeta `muestras/` queda
 * fuera de git, así que estos tests solo corren en la PC de quien hizo la captura.
 * Sirven para detectar si MIeL cambió sus páginas.
 */
const dir = join(process.cwd(), 'muestras')
const read = (name: string) => readFileSync(join(dir, `${name}.html`), 'utf8')

const DATE = /^\d{4}-\d{2}-\d{2}$/
const DATE_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$/

describe.skipIf(!existsSync(join(dir, 'interno.html')))('páginas reales capturadas', () => {
  it('página principal', () => {
    expect(parseUserName(read('interno'))).toMatch(/^[^,]+, .+/)
    const comisiones = parseMainPage(read('interno'))

    expect(comisiones.length).toBeGreaterThan(0)
    for (const c of comisiones) {
      expect(c.id).toMatch(/^\d+$/)
      expect(c.nombre).not.toBe('')
      expect(c.codigo).not.toBe('')
      expect(c.comision).not.toBe('')
      expect(c.rol).not.toBe('')
      expect(c.sinLeer.mensajes).toBeGreaterThanOrEqual(0)
      expect(c.sinLeer.foro).toBeGreaterThanOrEqual(0)
    }
    expect(new Set(comisiones.map((c) => c.id)).size).toBe(comisiones.length)
  })

  it('bandeja de entrada', () => {
    const { mensajes, paginas } = parseInbox(read('mensajes'))

    expect(paginas).toBeGreaterThanOrEqual(1)
    for (const m of mensajes) {
      expect(m.id).toMatch(/^\d+$/)
      expect(m.fecha).toMatch(DATE)
      expect(m.remitente).not.toBe('')
      expect(m.asunto).not.toBe('')
    }
  })

  it('temas del foro', () => {
    for (const t of parseForumTopics(read('foro'))) {
      expect(t.id).toMatch(/^\d+$/)
      expect(t.titulo).not.toBe('')
      expect(t.descripcion).not.toMatch(/^group|Tema p[uú]blico/)
      expect(t.mensajes).toBeGreaterThanOrEqual(0)
      if (t.mensajes > 0) expect(t.ultimoMensaje).toMatch(DATE_TIME)
    }
  })

  it('prácticas', () => {
    for (const p of parsePracticas(read('practicas'))) {
      expect(p.id).toMatch(/^\d+$/)
      expect(p.nombre).not.toBe('')
      expect(p.tipo).not.toBe('')
    }
  })

  it.skipIf(!existsSync(join(dir, 'practica.html')))('detalle de una práctica', () => {
    for (const paso of parsePractica(read('practica'))) {
      expect(paso.fecha).toMatch(DATE_TIME)
      if (paso.tipo === 'entrega') expect(paso.archivo).not.toBeNull()
      else expect(paso.estado).not.toBeNull()
    }
    const form = parseDeliveryForm(read('practica'))
    if (form) {
      expect(form.codPractica).toMatch(/^\d+$/)
      expect(form.docentes.length).toBeGreaterThan(0)
      if (form.grupal) expect(form.grupos.length).toBeGreaterThan(0)
    }
  })

  it.skipIf(!existsSync(join(dir, 'mensaje.html')))('mensaje abierto', () => {
    const m = parseMessage(read('mensaje'))

    expect(m.id).toMatch(/^\d+$/)
    expect(m.remitente).not.toBe('')
    expect(m.rol).not.toBe('')
    expect(m.fecha).toMatch(DATE_TIME)
    expect(m.texto.length).toBeGreaterThan(0)
  })

  it.skipIf(!existsSync(join(dir, 'mensaje.html')))('responder un mensaje', () => {
    const r = parseReplyForm(read('mensaje'))

    if (r) {
      expect(r.respondeA).toMatch(/^\d+$/)
      expect(r.destinatario.id).toMatch(/^\d+$/)
      expect(r.destinatario.tipo).toMatch(/^[a-z]+$/)
    }
  })

  it.skipIf(!existsSync(join(dir, 'redactar.html')))('redactar: solo docentes', () => {
    const docentes = parseComposeForm(read('redactar'))

    expect(docentes.length).toBeGreaterThan(0)
    for (const d of docentes) {
      expect(['tutor', 'tutores']).toContain(d.tipo)
      expect(d.id).toMatch(/^\d+$/)
      expect(d.nombre).not.toMatch(/^$|school|person/)
    }
  })

  it.skipIf(!existsSync(join(dir, 'enviados.html')))('bandeja de enviados', () => {
    for (const m of parseSentList(read('enviados'))) {
      expect(m.id).toMatch(/^\d+$/)
      expect(m.fecha).toMatch(DATE)
      expect(m.asunto).not.toBe('')
    }
  })

  it.skipIf(!existsSync(join(dir, 'enviado.html')))('mensaje enviado abierto', () => {
    const m = parseSentMessage(read('enviado'))

    expect(m.id).toMatch(/^\d+$/)
    expect(m.para).not.toBe('')
    expect(m.fecha).toMatch(DATE_TIME)
    expect(m.texto.length).toBeGreaterThan(0)
  })

  it.skipIf(!existsSync(join(dir, 'tema.html')))('publicaciones de un tema', () => {
    const posts = parseTopic(read('tema'))

    expect(posts.length).toBeGreaterThan(0)
    for (const p of posts) {
      expect(p.id).toMatch(/^\d+$/)
      expect(p.autor).not.toBe('')
      expect(p.rol).not.toMatch(/com|school|person/)
      expect(p.fecha).toMatch(DATE_TIME)
    }
  })

  it('calendario', () => {
    for (const e of parseCalendar(read('calendario'))) {
      expect(e.fecha).toMatch(DATE)
      expect(e.nombre).not.toBe('')
    }
  })

  it.skipIf(!existsSync(join(dir, 'archivos.html')))('material', () => {
    const carpetas = parseMaterial(read('archivos'))
    const elementos = carpetas.flatMap((c) => c.secciones.flatMap((s) => s.elementos))

    expect(carpetas.length).toBeGreaterThan(0)
    for (const c of carpetas) expect(c.nombre).not.toBe('')
    expect(elementos.some((e) => e.tipo === 'archivo')).toBe(true)
    for (const e of elementos) {
      expect(e.id).toMatch(/^\d+$/)
      expect(e.nombre).not.toBe('')
      expect(e.lectura).not.toBe('')
      expect(e.subida).toMatch(DATE)
      if (e.tipo === 'archivo') {
        expect(e.archivo).toMatch(/\.\w+$/)
        expect(e.bytes).toBeGreaterThan(0)
      } else {
        expect(e.url).toMatch(/^https?:\/\//)
      }
    }
  })
})
