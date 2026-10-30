import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import {
  NotLoggedInError,
  parseCalendar,
  parseDeliveryForm,
  parseForumTopics,
  parseInbox,
  parseMainPage,
  parseMaterial,
  isTeacher,
  parseComposeForm,
  parseMessage,
  parseMielDate,
  parsePractica,
  parsePracticas,
  parseReplyForm,
  parseSentList,
  parseSentMessage,
  parseTopic,
  parseUserName,
  UnexpectedPageError
} from '../src/core/miel/pages'

/** Páginas con la estructura de MIeL y datos inventados. */
const fixture = (name: string) => readFileSync(join(process.cwd(), 'fixtures', 'miel', `${name}.html`), 'utf8')

const LOGIN = '<html><body><main><h1>Ingresar</h1><form id="formLogin"></form></main></body></html>'

describe('página principal', () => {
  it('lee el nombre de la persona, como lo escribe MIeL', () => {
    expect(parseUserName(fixture('interno'))).toBe('PRUEBA, ALUMNO')
    expect(parseUserName('<main><h1>Materias activas</h1></main>')).toBeNull()
  })

  it('lee las comisiones con sus contadores de no leídos', () => {
    expect(parseMainPage(fixture('interno'))).toEqual([
      {
        id: '1001',
        nombre: 'Álgebra y Geometría',
        codigo: '2001',
        comision: '01-1300',
        rol: 'Alumno/a',
        sinLeer: { mensajes: 0, foro: 1 }
      },
      {
        id: '1002',
        nombre: 'PROGRAMACION INICIAL',
        codigo: '2002',
        comision: '04-2300',
        rol: 'Alumno/a',
        sinLeer: { mensajes: 4, foro: 12 }
      },
      {
        id: '1003',
        nombre: 'Introducción a la Ingeniería',
        codigo: '2003',
        comision: '05-4300',
        rol: 'Alumno/a',
        sinLeer: { mensajes: 0, foro: 0 }
      },
      {
        id: '9001001',
        nombre: 'Tutorías-DEP',
        codigo: 'TUTO_DEP',
        comision: '2026-INGRESO-02',
        rol: 'Alumno/a',
        sinLeer: { mensajes: 1, foro: 0 }
      }
    ])
  })

  it('sin materias devuelve una lista vacía', () => {
    const empty = '<main><h1 class="w3-left">Materias activas</h1><div class="curso-sortable"></div></main>'

    expect(parseMainPage(empty)).toEqual([])
  })
})

describe('bandeja de entrada', () => {
  it('lee los mensajes de la primera página y cuántas páginas hay', () => {
    expect(parseInbox(fixture('mensajes'))).toEqual({
      paginas: 2,
      mensajes: [
        {
          id: '70002',
          fecha: '2026-09-28',
          remitente: 'Docente, Ana',
          asunto: 'Resultados del examen',
          leido: true,
          adjunto: false,
          dePractica: false
        },
        {
          id: '70001',
          fecha: '2026-09-11',
          remitente: 'Docente, Ana',
          asunto: 'Fecha del primer parcial',
          leido: true,
          adjunto: false,
          dePractica: false
        }
      ]
    })
  })

  // Marcado confirmado con la captura del 14/10: mensajes sin leer y con adjunto.
  it('distingue un mensaje sin leer, con adjunto y de una práctica', () => {
    const html = fixture('mensajes')
      .replace('data-practica="0"\n                       data-estado="1"', 'data-practica="1"\n                       data-estado="0"')
      .replace('<td class="w3-right-align"></td>', '<td class="w3-right-align"><i class="material-icons">attach_file</i></td>')

    expect(parseInbox(html).mensajes[0]).toMatchObject({ id: '70002', leido: false, adjunto: true, dePractica: true })
    expect(parseInbox(html).mensajes[1]).toMatchObject({ id: '70001', leido: true, adjunto: false, dePractica: false })
  })

  it('una bandeja vacía no es un error', () => {
    const empty = '<main><h1 class="w3-left">Bandeja de Entrada</h1><p>No hay mensajes.</p></main>'

    expect(parseInbox(empty)).toEqual({ mensajes: [], paginas: 1 })
  })
})

describe('temas del foro', () => {
  it('lee cada tema con su cantidad de mensajes, el último y los no leídos', () => {
    expect(parseForumTopics(fixture('foro'))).toEqual([
      {
        id: '80001',
        titulo: 'General',
        descripcion: 'Tema para debates y consultas en general. Comisión 01-1300.',
        publico: false,
        abierto: true,
        mensajes: 0,
        ultimoMensaje: null,
        sinLeer: 0
      },
      {
        id: '80002',
        titulo: 'Clases de consultas',
        descripcion: 'Espacio de consultas',
        publico: true,
        abierto: true,
        mensajes: 42,
        ultimoMensaje: '2026-10-13T13:17:23',
        sinLeer: 1
      },
      {
        id: '80003',
        titulo: 'TP -Trabajos Prácticos Obligatorios',
        descripcion: 'Habilitación y cierre de TP',
        publico: true,
        abierto: true,
        mensajes: 1,
        ultimoMensaje: '2026-09-28T12:58:10',
        sinLeer: 0
      }
    ])
  })
})

describe('prácticas', () => {
  it('lee las prácticas; los datos que todavía no existen quedan vacíos', () => {
    expect(parsePracticas(fixture('practicas'))).toEqual([
      {
        id: '90001',
        nombre: 'Guía de ejercicios N2',
        unidad: '2001-Álgebra y Geometría',
        tipo: 'Obligatoria',
        vencimiento: null,
        entrega: null,
        correccion: null,
        estado: null,
        nota: null
      },
      {
        id: '0',
        nombre: 'Otras prácticas',
        unidad: 'Otras prácticas',
        tipo: 'Opcional',
        vencimiento: null,
        entrega: null,
        correccion: null,
        estado: null,
        nota: null
      }
    ])
  })

  // Formato inferido: en la muestra real ninguna práctica tenía fechas, estado ni nota.
  it('lee fechas, estado y nota cuando están cargados', () => {
    const cells = ['20/10/2026', '18/10/2026 21:05', '25/10/2026', 'Aprobado', '8']
    let i = 0
    const html = fixture('practicas').replace(/<td class="w3-cell-middle">---<\/td>/g, (cell) =>
      i < cells.length ? `<td class="w3-cell-middle">${cells[i++]}</td>` : cell
    )

    expect(parsePracticas(html)[0]).toMatchObject({
      vencimiento: '2026-10-20',
      entrega: '2026-10-18T21:05:00',
      correccion: '2026-10-25',
      estado: 'Aprobado',
      nota: '8'
    })
  })
})

describe('detalle de una práctica', () => {
  it('lee entregas y correcciones, de la más nueva a la más vieja', () => {
    expect(parsePractica(fixture('practica'))).toEqual([
      {
        tipo: 'correccion',
        fecha: '2026-10-06T18:30:00',
        estado: 'A CORREGIR',
        nota: '4',
        observaciones: 'Falta justificar el ejercicio 3.\nVuelvan a entregar antes del 24/10.',
        corrector: 'DOCENTE, ANA'
      },
      {
        tipo: 'entrega',
        numero: 1,
        fecha: '2026-10-03T21:05:40',
        archivo: 'guia-2-grupo-3.pdf',
        grupo: 'Grupo 03',
        mensaje: 'Entrega del grupo 3'
      },
      { tipo: 'correccion', fecha: '2026-10-01T09:00:00', estado: 'VENCIDO', nota: null, observaciones: null, corrector: 'DOCENTE, ANA' }
    ])
  })

  it('nunca guarda los integrantes del grupo', () => {
    expect(JSON.stringify(parsePractica(fixture('practica')))).not.toMatch(/ALUMN|10000001/)
  })

  it('sin entregas ni correcciones, el historial queda vacío', () => {
    const html = fixture('practica').replace(/<br \/>\s*<div class="w3-padding correccion">[\s\S]*<div class="w3-right-align">/, '<div>')

    expect(parsePractica(html)).toEqual([])
  })

  it('una entrega individual no tiene grupo', () => {
    const html = fixture('practica').replace(/S&Iacute; - <strong>Grupo 03<\/strong>[^<]*(<br \/>[^<]*)*/, 'NO')

    expect(parsePractica(html)[1]).toMatchObject({ tipo: 'entrega', grupo: null })
  })

  it('otra página, o sin sesión, es un error', () => {
    expect(() => parsePractica(fixture('practicas'))).toThrow(UnexpectedPageError)
    expect(() => parsePractica(LOGIN)).toThrow(NotLoggedInError)
  })
})

describe('formulario de entrega', () => {
  it('lee los docentes, si es grupal y los grupos, sin las opciones "-- Seleccione --"', () => {
    expect(parseDeliveryForm(fixture('practica'))).toEqual({
      codPractica: '90001',
      docentes: [
        { id: '0', nombre: 'Todos los docentes de la comisión' },
        { id: '5001', nombre: 'DOCENTE, ANA' }
      ],
      grupal: true,
      grupos: [
        { id: '7003', nombre: 'Grupo 03' },
        { id: '0', nombre: 'Otro grupo' }
      ]
    })
  })

  it('una individual no trae la casilla ni los grupos', () => {
    const html = fixture('practica')
      .replace(/<div class="w3-padding-4">\s*<label for="grupal">[\s\S]*?<\/script>/, '')
    expect(parseDeliveryForm(html)).toMatchObject({ grupal: false, grupos: [] })
  })

  it('el script que marca la casilla no alcanza: sin la casilla no es grupal', () => {
    const html = fixture('practica').replace(/<input type="checkbox" id="grupal"[^>]*>/, '')
    expect(parseDeliveryForm(html)).toMatchObject({ grupal: false, grupos: [] })
  })

  it('si MIeL no muestra el formulario, no hay cómo entregar', () => {
    expect(parseDeliveryForm(fixture('practica').replace(/<form id="formNuevaEntrega"[\s\S]*?<\/form>/, ''))).toBeNull()
  })

  it('si el formulario se manda a otra dirección, MIeL cambió: no se entrega a ciegas', () => {
    const html = fixture('practica').replace('/portafolio/event/nuevaEntrega/comision/1001', '/portafolio/event/otraCosa/comision/1001')
    expect(() => parseDeliveryForm(html)).toThrow(UnexpectedPageError)
  })

  it('otra página, sin sesión o sin docentes, es un error', () => {
    expect(() => parseDeliveryForm(fixture('practicas'))).toThrow(UnexpectedPageError)
    expect(() => parseDeliveryForm(LOGIN)).toThrow(NotLoggedInError)
    expect(() => parseDeliveryForm(fixture('practica').replace(/<option value="\d+">[^<]*<\/option>/g, ''))).toThrow(UnexpectedPageError)
  })
})

describe('calendario', () => {
  it('lee los eventos próximos y pasados y los asocia a su comisión', () => {
    expect(parseCalendar(fixture('calendario'))).toEqual([
      {
        fecha: '2026-10-30',
        comisionId: '1001',
        curso: 'Álgebra y Geometría (Com: 01-1300)',
        nombre: 'Primer parcial',
        lugar: 'Aula 12',
        horario: '19:00'
      },
      {
        fecha: '2026-10-02',
        comisionId: '1002',
        curso: 'PROGRAMACION INICIAL (Com: 04-2300)',
        nombre: 'Recuerde completar encuesta "Aula invertida"',
        lugar: '',
        horario: ''
      }
    ])
  })

  it('un evento del calendario personal no pertenece a ninguna comisión', () => {
    const html = fixture('calendario').replace('<td>PROGRAMACION INICIAL (Com: 04-2300)</td>', '<td>Calendario personal</td>')

    expect(parseCalendar(html)[1]).toMatchObject({ comisionId: null, curso: 'Calendario personal' })
  })

  it('sin eventos devuelve una lista vacía', () => {
    const empty = '<main><h1>Eventos</h1><h3>Eventos pr&oacute;ximos</h3><p>No hay pr&oacute;ximos eventos programados.</p></main>'

    expect(parseCalendar(empty)).toEqual([])
  })
})

describe('páginas inesperadas', () => {
  const parsers = { parseMainPage, parseInbox, parseForumTopics, parsePracticas, parseCalendar, parseMaterial }

  it.each(Object.entries(parsers))('%s avisa que la sesión venció si llega la página de ingreso', (_name, parser) => {
    expect(() => parser(LOGIN)).toThrow(NotLoggedInError)
  })

  it.each(Object.entries(parsers))('%s avisa si llega otra página', (_name, parser) => {
    expect(() => parser('<main><h1>Sitio en mantenimiento</h1></main>')).toThrow(UnexpectedPageError)
    expect(() => parser('')).toThrow(UnexpectedPageError)
  })

  it('no confunde una página con otra', () => {
    expect(() => parseInbox(fixture('interno'))).toThrow(UnexpectedPageError)
    expect(() => parseMainPage(fixture('foro'))).toThrow(UnexpectedPageError)
  })

  it('avisa si a una materia le falta el número de comisión', () => {
    const html = fixture('interno').replace('data-id="1002"', 'data-id=""')

    expect(() => parseMainPage(html)).toThrow(UnexpectedPageError)
  })
})

describe('material', () => {
  it('lee carpetas, secciones, archivos, links y videos en el orden de MIeL', () => {
    expect(parseMaterial(fixture('archivos'))).toEqual([
      {
        nombre: '2001-Álgebra y Geometría',
        descripcion: null,
        secciones: [
          {
            nombre: 'Programa',
            descripcion: null,
            elementos: [
              {
                id: '70001',
                tipo: 'archivo',
                nombre: 'Programa de la materia',
                descripcion: 'Contenidos y forma de evaluación.',
                lectura: 'Obligatoria',
                subida: '2026-08-10',
                bytes: 1289 * 1024,
                url: '/contenido/event/descargarElemento/comision/1001/a/2001%5C_programa-2026.pdf/id/70001',
                archivo: 'programa-2026.pdf'
              }
            ]
          },
          {
            nombre: 'Clase 1',
            descripcion: 'Vectores',
            elementos: [
              {
                id: '70002',
                tipo: 'archivo',
                nombre: 'Esquema de vectores',
                descripcion: null,
                lectura: 'Complementaria',
                subida: '2026-08-12',
                bytes: 96 * 1024,
                url: '/contenido/event/descargarElemento/comision/1001/a/2001%5C_esquema-vectores.png/id/70002',
                archivo: 'esquema-vectores.png'
              },
              {
                id: '70003',
                tipo: 'link',
                nombre: 'Simulador de vectores',
                descripcion: null,
                lectura: 'Obligatoria',
                subida: '2026-08-12',
                bytes: null,
                url: 'https://example.com/simulador-vectores',
                archivo: null
              }
            ]
          }
        ]
      },
      {
        nombre: 'Unidad 2: Matrices',
        descripcion: 'Matrices y determinantes.',
        secciones: [
          {
            nombre: 'Clase grabada',
            descripcion: null,
            elementos: [
              {
                id: '70004',
                tipo: 'video',
                nombre: 'Clase de matrices',
                descripcion: 'Clase en vivo.',
                lectura: 'Complementaria',
                subida: '2026-09-01',
                bytes: null,
                url: 'https://www.youtube.com/watch?v=prueba00001',
                archivo: null
              }
            ]
          }
        ]
      }
    ])
  })

  it('una comisión sin material no tiene carpetas', () => {
    expect(parseMaterial('<main><h1>Archivos</h1><div class="w3-accordion"></div></main>')).toEqual([])
  })

  it('avisa si un archivo no tiene enlace de descarga o número', () => {
    const sinEnlace = fixture('archivos').replace('/contenido/event/descargarElemento/comision/1001/a/2001%5C_programa-2026.pdf/id/70001', '/otra/cosa')
    const sinNumero = fixture('archivos').replace('data-id-archivo = "70003"', 'data-id-archivo = ""')

    expect(() => parseMaterial(sinEnlace)).toThrow(UnexpectedPageError)
    expect(() => parseMaterial(sinNumero)).toThrow(UnexpectedPageError)
  })
})

describe('parseMielDate', () => {
  it('convierte las fechas de MIeL', () => {
    expect(parseMielDate('02/10/2026')).toBe('2026-10-02')
    expect(parseMielDate('13/10/2026 13:17:23')).toBe('2026-10-13T13:17:23')
    expect(parseMielDate('13/10/2026 13:17')).toBe('2026-10-13T13:17:00')
    expect(parseMielDate('---')).toBeNull()
    expect(parseMielDate('mañana')).toBeNull()
  })
})

describe('mensaje abierto', () => {
  it('lee remitente, rol, fecha y el texto con un renglón por párrafo', () => {
    expect(parseMessage(fixture('mensaje'))).toEqual({
      id: '70002',
      asunto: 'Entrega del TP 1',
      remitente: 'Docente, Ana',
      rol: 'Tutor/a',
      fecha: '2026-09-28T18:30:05',
      texto: [
        'Hola a todos.',
        '',
        'Les recuerdo que la entrega del TP 1 es el viernes 17/10 hasta las 23:59.',
        '',
        'Se entrega por el Portafolio, en un solo archivo PDF.',
        'Cualquier duda, al foro de consultas.',
        '',
        'Saludos.'
      ].join('\n')
    })
  })

  it('avisa si llega otra página', () => {
    expect(() => parseMessage(fixture('mensajes'))).toThrow(UnexpectedPageError)
    expect(() => parseMessage(LOGIN)).toThrow(NotLoggedInError)
  })
})

describe('escribir mensajes', () => {
  it('responder: el número del mensaje y quien lo escribió, que MIeL deja fijo como destinatario', () => {
    expect(parseReplyForm(fixture('mensaje'))).toEqual({ respondeA: '70002', destinatario: { tipo: 'tutor', id: '501' } })
  })

  it('responder: otro tipo de contacto y un nombre con punto y coma se leen igual', () => {
    const page = fixture('mensaje')
      .replaceAll('"contactName":"Docente, Ana"', '"contactName":"Docente; Ana"')
      .replaceAll('"contactType":"tutor"', '"contactType":"alumno_comision"')

    expect(parseReplyForm(page)).toEqual({ respondeA: '70002', destinatario: { tipo: 'alumno_comision', id: '501' } })
  })

  it('responder: sin remitente, como el script de MIeL, al primer destinatario', () => {
    const page = fixture('mensaje')
      .replaceAll(/var remitente = \{.*\};/g, 'var remitente = null;')
      .replace('var destinatario = [];', 'var destinatario = [{"contactId":502,"contactName":"AYUDANTE, BRUNO","contactType":"tutor"}];')

    expect(parseReplyForm(page)).toEqual({ respondeA: '70002', destinatario: { tipo: 'tutor', id: '502' } })
  })

  it('sin formulario o sin remitente no se puede responder; con otra dirección o sin el texto, no se manda a ciegas', () => {
    const page = fixture('mensaje')
    expect(parseReplyForm(fixture('mensajes'))).toBeNull()
    expect(parseReplyForm(page.replaceAll(/var remitente = \{.*\};/g, 'var remitente = null;'))).toBeNull()
    expect(() => parseReplyForm(page.replace('event/enviarRespuesta', 'event/otraCosa'))).toThrow(UnexpectedPageError)
    expect(() => parseReplyForm(page.replace('id="textoBase64"', 'id="otro"'))).toThrow(UnexpectedPageError)
    expect(() => parseReplyForm(LOGIN)).toThrow(NotLoggedInError)
  })

  it('redactar: solo los docentes, con "Todos los tutores"; de los alumnos no lee nada', () => {
    const docentes = parseComposeForm(fixture('redactar'))

    expect(docentes).toEqual([
      { tipo: 'tutores', id: '0', nombre: 'Todos los tutores' },
      { tipo: 'tutor', id: '501', nombre: 'Docente, Ana' },
      { tipo: 'tutor', id: '502', nombre: 'AYUDANTE, BRUNO' }
    ])
    expect(JSON.stringify(docentes)).not.toMatch(/CARLA|DIEGO|9001|9002/)
  })

  it('redactar: otra página, otra dirección, sin asunto o sin docentes no sirven', () => {
    const page = fixture('redactar')
    expect(() => parseComposeForm(fixture('mensajes'))).toThrow(UnexpectedPageError)
    expect(() => parseComposeForm(page.replace('event/enviarMensaje', 'event/guardarBorrador'))).toThrow(UnexpectedPageError)
    expect(() => parseComposeForm(page.replace('id="asunto"', 'id="otro"'))).toThrow(UnexpectedPageError)
    // Sin `title` y con el nombre dentro de otra etiqueta, el nombre quedaría vacío.
    expect(() =>
      parseComposeForm(page.replace(' title="Docente, Ana">', '>').replace(/(<\/i>\s*)Docente, Ana/, '$1<span>Docente, Ana</span>'))
    ).toThrow(UnexpectedPageError)
    expect(parseComposeForm(page.replace(/(<\/i>\s*)Docente, Ana/, '$1<span>Docente, Ana</span>'))[1]?.nombre).toBe('Docente, Ana')
    expect(() => parseComposeForm(page.replaceAll(/data-type="tutor(es)?"/g, 'data-type="alumno"'))).toThrow(UnexpectedPageError)
    expect(() => parseComposeForm(LOGIN)).toThrow(NotLoggedInError)
  })

  it('enviados: número, fecha sin hora, destinatario y asunto, del más nuevo al más viejo', () => {
    expect(parseSentList(fixture('enviados'))).toEqual([
      { id: '70601', fecha: '2026-10-20', destinatario: 'Docente, Ana', asunto: 'Consulta sobre el TP 1' },
      { id: '70600', fecha: '2026-10-06', destinatario: 'Todos los tutores', asunto: 'Fecha del parcial' }
    ])
    expect(() => parseSentList(fixture('mensajes'))).toThrow(UnexpectedPageError)
  })

  it('un enviado abierto: asunto, destinatario, fecha con hora y texto', () => {
    expect(parseSentMessage(fixture('enviado'))).toEqual({
      id: '70601',
      asunto: 'Consulta sobre el TP 1',
      para: 'Docente, Ana',
      fecha: '2026-10-20T21:05:40',
      texto: ['Hola, Ana.', '', '¿El TP 1 se puede entregar en grupos de tres?', '', 'Gracias.'].join('\n')
    })
    expect(() => parseSentMessage(fixture('mensajes'))).toThrow(UnexpectedPageError)
  })

  it('un enviado abierto: el número sale de "Reenviar", no de un enlace dentro del texto; sin "Para:" no sirve', () => {
    const page = fixture('enviado')
    const conEnlace = page.replace(
      '<p>Gracias.</p>',
      '<p>Como en <a href="https://miel.unlam.edu.ar/mensajeria/redactar/comision/1001/enviado/70999">el anterior</a>.</p>'
    )

    expect(parseSentMessage(conEnlace).id).toBe('70601')
    expect(() => parseSentMessage(page.replace('<div class="w3-text-grey">Para: Docente, Ana</div>', ''))).toThrow(UnexpectedPageError)
    expect(() => parseSentMessage(LOGIN)).toThrow(NotLoggedInError)
  })
})

describe('publicaciones de un tema', () => {
  it('lee cada publicación con su autor, rol sin la comisión, fecha y texto', () => {
    expect(parseTopic(fixture('tema'))).toEqual([
      {
        id: '81001',
        hiloId: '81001',
        autor: 'Docente, Ana',
        rol: 'Tutor/a',
        fecha: '2026-10-10T09:15:00',
        texto: 'La clase de consulta del jueves 16/10 pasa al viernes 17/10 a las 18 hs.'
      },
      {
        id: '81002',
        hiloId: '81001',
        autor: 'ALUMNO, BRUNO',
        rol: 'Alumno/a',
        fecha: '2026-10-12T20:41:10',
        texto: '¿Es presencial?'
      },
      {
        id: '81003',
        hiloId: '81001',
        autor: 'Docente, Ana',
        rol: 'Tutor/a',
        fecha: '2026-10-13T13:17:23',
        texto: 'Sí, en el aula 12.\nTraigan sus dudas por escrito.'
      }
    ])
  })

  it('distingue a los docentes de los alumnos', () => {
    expect(isTeacher('Tutor/a')).toBe(true)
    expect(isTeacher('Alumno/a')).toBe(false)
  })

  it('sin rol no cuenta como docente: ante la duda no se guarda la publicación', () => {
    expect(isTeacher('')).toBe(false)
    expect(isTeacher('   ')).toBe(false)
  })

  it('avisa si llega otra página', () => {
    expect(() => parseTopic(fixture('foro'))).toThrow(UnexpectedPageError)
    expect(() => parseTopic(LOGIN)).toThrow(NotLoggedInError)
  })
})
