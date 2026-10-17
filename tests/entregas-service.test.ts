import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { EntregasService, sameFile } from '../src/core/entregas/entregas-service'
import { BrakeError } from '../src/core/brake/brake'
import { NotLoggedInError } from '../src/core/miel/pages'
import { MielError } from '../src/core/miel/session'
import type { Upload } from '../src/core/miel/upload'
import type { EntregaHecha, PasoHistorial, Practica } from '../src/core/miel/pages'
import type { FormularioDeEntrega } from '../src/shared/entregas'

const FORM: FormularioDeEntrega = { codPractica: '90001', docentes: [{ id: '0', nombre: 'Todos' }], grupal: false, grupos: [] }

/** Páginas de mentira: cada pedido devuelve lo siguiente de la lista, o lo lanza si es un error. */
function pages(...results: (FormularioDeEntrega | Error)[]) {
  const asked: string[] = []
  return {
    asked,
    deliveryPage: async (comisionId: string, practicaId: string) => {
      asked.push(`${comisionId}/${practicaId}`)
      const next = results.shift()!
      if (next instanceof Error) throw next
      return { form: next, entregas: 0 }
    },
    deliver: async () => {
      throw new Error('Estos tests no envían nada')
    },
    practica: async (): Promise<PasoHistorial[]> => [],
    practicas: async (): Promise<Practica[]> => []
  }
}

describe('formulario de entrega', () => {
  it('lo lee de la práctica pedida', async () => {
    const p = pages(FORM)
    expect(await new EntregasService(p, async () => true).form('1001', '90001')).toBe(FORM)
    expect(p.asked).toEqual(['1001/90001'])
  })

  it('con la sesión vencida vuelve a entrar y lo pide una vez más', async () => {
    const p = pages(new NotLoggedInError(), FORM)
    let logins = 0
    const service = new EntregasService(p, async () => ++logins > 0)

    expect(await service.form('1001', '90001')).toBe(FORM)
    expect(logins).toBe(1)
    expect(p.asked).toHaveLength(2)
  })

  it('si no puede volver a entrar, o el error es otro, no reintenta', async () => {
    const vencida = pages(new NotLoggedInError())
    await expect(new EntregasService(vencida, async () => false).form('1001', '90001')).rejects.toThrow(NotLoggedInError)
    expect(vencida.asked).toHaveLength(1)

    const caida = pages(new Error('sin conexión'))
    await expect(new EntregasService(caida, async () => true).form('1001', '90001')).rejects.toThrow('sin conexión')
    expect(caida.asked).toHaveLength(1)
  })
})

describe('preparar la entrega', () => {
  const GRUPAL: FormularioDeEntrega = {
    codPractica: '90001',
    docentes: [
      { id: '0', nombre: 'Todos' },
      { id: '5001', nombre: 'DOCENTE, ANA' }
    ],
    grupal: true,
    grupos: [
      { id: '7003', nombre: 'Grupo 03' },
      { id: '0', nombre: 'Otro grupo' }
    ]
  }
  const RUTA = join(process.cwd(), 'caja.pdf')
  const pedido = { comisionId: '1001', practicaId: '90001', docente: '5001', grupo: '7003', mensaje: 'Va la corrección.' }

  /** Un servicio que ya leyó el formulario, con un disco de mentira. */
  async function ready(form: FormularioDeEntrega, file: { size: number; isFile: boolean } | null = { size: 2_516_582, isFile: true }) {
    const service = new EntregasService(pages(form), async () => true, {
      stat: async () => {
        if (!file) throw new Error('ENOENT')
        return { size: file.size, isFile: () => file.isFile }
      },
      now: () => new Date(2026, 9, 16, 16, 40)
    })
    await service.form('1001', '90001')
    return service
  }

  it('arma los campos del formulario de MIeL, con el número de práctica del formulario', async () => {
    const envio = await (await ready(GRUPAL)).prepare(pedido, RUTA)
    expect(envio).toEqual({
      campos: { codPractica: '90001', tutorDestinatario: '5001', observaciones: 'Va la corrección.', grupal: 'on', grupo: '7003' },
      archivo: { ruta: RUTA, nombre: 'caja.pdf', bytes: 2_516_582 }
    })
  })

  it('una individual no manda grupo', async () => {
    const envio = await (await ready(FORM)).prepare({ ...pedido, docente: '0', grupo: null }, RUTA)
    expect(envio.campos).toEqual({ codPractica: '90001', tutorDestinatario: '0', observaciones: 'Va la corrección.' })
  })

  it('la simulación devuelve el comprobante sin pedirle nada más a MIeL', async () => {
    const p = pages(GRUPAL)
    const service = new EntregasService(p, async () => true, { stat: async () => ({ size: 10, isFile: () => true }), now: () => new Date(2026, 9, 16, 16, 40) })
    await service.form('1001', '90001')

    expect(await service.simulate(pedido, RUTA)).toEqual({ fecha: '2026-10-16T16:40', archivo: 'caja.pdf', bytes: 10, simulada: true })
    expect(p.asked).toHaveLength(1)
  })

  it.each([
    ['sin haber leído el formulario', async () => new EntregasService(pages(), async () => true).prepare(pedido, RUTA), /Primero hay que leer/],
    ['un docente que no está', async () => (await ready(GRUPAL)).prepare({ ...pedido, docente: '9999' }, RUTA), /docente/],
    ['"Otro grupo"', async () => (await ready(GRUPAL)).prepare({ ...pedido, grupo: '0' }, RUTA), /grupo/],
    ['una grupal sin grupo', async () => (await ready(GRUPAL)).prepare({ ...pedido, grupo: null }, RUTA), /grupo/],
    ['un grupo en una individual', async () => (await ready(FORM)).prepare({ ...pedido, docente: '0' }, RUTA), /grupo/],
    ['un mensaje demasiado largo', async () => (await ready(GRUPAL)).prepare({ ...pedido, mensaje: 'x'.repeat(2001) }, RUTA), /2000 caracteres/],
    ['una ruta relativa', async () => (await ready(GRUPAL)).prepare(pedido, 'caja.pdf'), /No se encontró/],
    ['un archivo que ya no está', async () => (await ready(GRUPAL, null)).prepare(pedido, RUTA), /movido o borrado/],
    ['una carpeta', async () => (await ready(GRUPAL, { size: 0, isFile: false })).prepare(pedido, RUTA), /no es un archivo/],
    ['un archivo vacío', async () => (await ready(GRUPAL, { size: 0, isFile: true })).prepare(pedido, RUTA), /vacío/],
    ['uno de más de 40 MB', async () => (await ready(GRUPAL, { size: 40 * 1024 * 1024 + 1, isFile: true })).prepare(pedido, RUTA), /40 MB/]
  ])('rechaza %s', async (_caso, attempt, message) => {
    await expect(attempt()).rejects.toThrow(message)
  })

  it('si MIeL deja de mostrar el formulario, lo leído antes ya no sirve', async () => {
    const service = new EntregasService(pages(GRUPAL, null as unknown as FormularioDeEntrega), async () => true, { stat: async () => ({ size: 10, isFile: () => true }) })
    await service.form('1001', '90001')
    await service.form('1001', '90001')
    await expect(service.prepare(pedido, RUTA)).rejects.toThrow(/Primero hay que leer/)
  })
})

describe('enviar la entrega', () => {
  const RUTA = join(process.cwd(), 'tp.pdf')
  const pedido = { comisionId: '1001', practicaId: '90001', docente: '0', grupo: null, mensaje: '' }
  const real = (token = 'a') => ({ token, simulada: false })

  const ANTERIOR: EntregaHecha = { tipo: 'entrega', numero: 1, fecha: '2026-10-03T21:05:40', archivo: 'v1.pdf', grupo: null, mensaje: null }
  const NUEVA: EntregaHecha = { tipo: 'entrega', numero: 2, fecha: '2026-10-17T10:05:12', archivo: 'tp.pdf', grupo: null, mensaje: null }
  const PRACTICA: Practica = { id: '90001', nombre: 'Guía 2', unidad: '', tipo: 'Obligatoria', vencimiento: null, entrega: '2026-10-17T10:05:12', correccion: null, estado: null, nota: null }

  /**
   * MIeL de mentira: el formulario está, con una entrega anterior, y la entrega responde lo que
   * se le cargue. Después, el detalle de la práctica muestra `after` (de entrada, la entrega nueva arriba).
   */
  function setup(
    options: {
      deliver?: () => Promise<void>
      simulation?: boolean
      file?: Uint8Array
      form?: () => FormularioDeEntrega | null
      after?: () => Promise<PasoHistorial[]>
      anotar?: () => Promise<void>
    } = {}
  ) {
    const asked: string[] = []
    const uploads: Upload[] = []
    const saved: string[] = []
    const registered: unknown[] = []
    /** Las entregas anotadas para seguir buscándolas, sin las que se borraron después. */
    const unconfirmed: unknown[] = []
    const file = options.file ?? new Uint8Array([37, 80, 68, 70])
    const service = new EntregasService(
      {
        deliveryPage: async (c, p) => (asked.push(`form ${c}/${p}`), { form: options.form ? options.form() : FORM, entregas: 1 }),
        deliver: async (c, upload) => {
          asked.push(`deliver ${c}`)
          uploads.push(upload)
          await (options.deliver ?? (async () => {}))()
        },
        practica: async (c, p) => (asked.push(`practica ${c}/${p}`), (options.after ?? (async () => [NUEVA, ANTERIOR]))()),
        practicas: async (c) => (asked.push(`practicas ${c}`), [PRACTICA])
      },
      async () => true,
      {
        stat: async () => ({ size: 4, isFile: () => true }),
        readFile: async () => file,
        simulation: () => options.simulation ?? false,
        now: () => new Date(2026, 9, 17, 10, 5),
        store: {
          savePracticas: async (c, list) => (saved.push(`practicas ${c} ${list.length}`), 1),
          savePractica: async (c, p, historial) => (saved.push(`practica ${c}/${p} ${historial.length}`), 1)
        },
        onRegistered: async (entrega) => void registered.push(entrega),
        pendientes: {
          add: async (entrega) => {
            await (options.anotar ?? (async () => {}))()
            unconfirmed.push(entrega)
          },
          remove: async (entrega) => void unconfirmed.splice(unconfirmed.indexOf(entrega), 1)
        }
      }
    )
    return { service, asked, uploads, saved, registered, unconfirmed }
  }

  it('relee el formulario, manda el archivo una vez y comprueba en MIeL que figure', async () => {
    const { service, asked, uploads, saved, registered } = setup()
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toEqual({
      estado: 'registrada',
      comprobante: { fecha: '2026-10-17T10:05', archivo: 'tp.pdf', bytes: 4, simulada: false },
      enMiel: { fecha: '2026-10-17T10:05:12', numero: 2 }
    })
    expect(asked).toEqual(['form 1001/90001', 'form 1001/90001', 'deliver 1001', 'practica 1001/90001', 'practicas 1001'])
    // La lista primero, como en una vuelta: el historial se guarda sobre una práctica que ya existe.
    expect(saved).toEqual(['practicas 1001 1', 'practica 1001/90001 2'])
    expect(registered).toEqual([{ comisionId: '1001', practicaId: '90001', fecha: '2026-10-17T10:05:12', numero: 2 }])
    expect(uploads[0]).toMatchObject({
      fields: { codPractica: '90001', tutorDestinatario: '0', observaciones: '' },
      file: { field: 'archivo', name: 'tp.pdf', data: new Uint8Array([37, 80, 68, 70]) }
    })
  })

  it('la misma confirmación pedida dos veces sale una sola vez y da el mismo resultado', async () => {
    const { service, asked } = setup()
    await service.form('1001', '90001')

    const [first, second] = await Promise.all([service.send(pedido, RUTA, real('x')), service.send(pedido, RUTA, real('x'))])

    expect(second).toBe(first)
    expect(asked.filter((a) => a.startsWith('deliver'))).toHaveLength(1)
    await service.send(pedido, RUTA, real('x'))
    expect(asked.filter((a) => a.startsWith('deliver'))).toHaveLength(1)
  })

  it('hay una entrega en curso durante la cuenta para deshacer y mientras sale', async () => {
    let clock = new Date(2026, 9, 17, 10, 5, 0).getTime()
    const service = new EntregasService(pages(), async () => true, { now: () => new Date(clock) })
    expect(service.inProgress).toBe(false)

    service.countdown(true)
    expect(service.inProgress).toBe(true)
    service.countdown(false)
    expect(service.inProgress).toBe(false)

    // Si la ventana se cae en plena cuenta y no avisa que terminó, al rato deja de contar.
    service.countdown(true)
    clock += 29_000
    expect(service.inProgress).toBe(true)
    clock += 2_000
    expect(service.inProgress).toBe(false)

    let finish!: () => void
    const { service: sending } = setup({ deliver: () => new Promise<void>((resolve) => (finish = resolve)) })
    await sending.form('1001', '90001')
    const result = sending.send(pedido, RUTA, real())
    expect(sending.inProgress).toBe(true)
    await waitFor(() => finish !== undefined)
    finish()
    await result
    expect(sending.inProgress).toBe(false)
  })

  it('mientras sale una entrega no deja salir otra', async () => {
    let finish!: () => void
    const { service, asked } = setup({ deliver: () => new Promise<void>((resolve) => (finish = resolve)) })
    await service.form('1001', '90001')

    const first = service.send(pedido, RUTA, real('a'))
    expect(service.busy).toBe(true)
    await expect(service.send(pedido, RUTA, real('b'))).rejects.toThrow(/Ya hay una entrega saliendo/)

    await waitFor(() => asked.includes('deliver 1001'))
    finish()
    await first
    expect(service.busy).toBe(false)
    await service.idle()
  })

  it('si falla después de salir y MIeL sigue sin responder, no reintenta: avisa que no se sabe si llegó', async () => {
    const { service, asked } = setup({
      deliver: async () => Promise.reject(new MielError('network', 'MIeL no respondió en 60 segundos')),
      after: async () => Promise.reject(new MielError('network', 'No se pudo conectar con MIeL'))
    })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({ estado: 'sinConfirmar', detalle: 'MIeL no respondió en 60 segundos' })
    expect(asked.filter((a) => a.startsWith('deliver'))).toHaveLength(1)
  })

  it('si falló la respuesta pero la entrega figura en MIeL, quedó registrada', async () => {
    const { service, registered } = setup({ deliver: async () => Promise.reject(new MielError('network', 'MIeL no respondió en 60 segundos')) })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({ estado: 'registrada', enMiel: { numero: 2 } })
    expect(registered).toHaveLength(1)
  })

  it('la da por registrada aunque MIeL muestre el nombre con otros espacios, signos o tildes', async () => {
    const { service, registered } = setup({ after: async () => [{ ...NUEVA, archivo: 'TP.PDF' }, ANTERIOR] })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({ estado: 'registrada' })
    expect(registered).toHaveLength(1)
  })

  it('si la entrega de más es de otro archivo (en una grupal, la de un compañero), no la da por registrada', async () => {
    const { service, registered } = setup({ after: async () => [{ ...NUEVA, archivo: 'de-un-companero.pdf' }, ANTERIOR] })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({ estado: 'sinConfirmar', detalle: expect.stringMatching(/otro archivo \(de-un-companero\.pdf\)/) })
    expect(registered).toEqual([])
  })

  it('al cerrar la app espera solo la subida, y después no deja salir otra', async () => {
    let finish!: () => void
    let checked!: () => void
    const { service, asked } = setup({
      deliver: () => new Promise<void>((resolve) => (finish = resolve)),
      after: () => new Promise((resolve) => (checked = () => resolve([NUEVA, ANTERIOR])))
    })
    await service.form('1001', '90001')
    const result = service.send(pedido, RUTA, real('a'))
    await waitFor(() => asked.includes('deliver 1001'))

    let idle = false
    const closing = service.idle().then(() => (idle = true))
    await new Promise((resolve) => setTimeout(resolve, 5))
    expect(idle).toBe(false)
    finish()
    await closing
    // La comprobación sigue, pero ya no hace falta esperarla para cerrar.
    expect(asked.at(-1)).toBe('practica 1001/90001')

    checked()
    await result
    await expect(service.send(pedido, RUTA, real('b'))).rejects.toThrow(/se está cerrando/)
  })

  it('si MIeL respondió pero la entrega no figura, no la da por registrada', async () => {
    const { service, asked, saved, registered } = setup({ after: async () => [ANTERIOR] })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({ estado: 'sinConfirmar', detalle: expect.stringMatching(/todavía no figura/) })
    expect(asked).not.toContain('practicas 1001')
    expect(saved).toEqual([])
    expect(registered).toEqual([])
  })

  it('una sin confirmar queda anotada para seguir buscándola; una registrada, no', async () => {
    const muda = setup({ deliver: async () => Promise.reject(new MielError('network', 'MIeL no respondió en 60 segundos')), after: async () => [ANTERIOR] })
    await muda.service.form('1001', '90001')
    await muda.service.send(pedido, RUTA, real())
    expect(muda.unconfirmed).toEqual([
      { comisionId: '1001', practicaId: '90001', archivo: 'tp.pdf', entregasAntes: 1, enviadaEl: new Date(2026, 9, 17, 10, 5).toISOString() }
    ])

    const { service, unconfirmed } = setup()
    await service.form('1001', '90001')
    await service.send(pedido, RUTA, real())
    expect(unconfirmed).toEqual([])
  })

  it('se anota antes de salir: si la app se cierra antes de comprobarla, se sigue buscando igual', async () => {
    let finish!: () => void
    const { service, asked, unconfirmed } = setup({ deliver: () => new Promise<void>((resolve) => (finish = resolve)) })
    await service.form('1001', '90001')
    const sent = service.send(pedido, RUTA, real())

    await waitFor(() => asked.includes('deliver 1001'))
    expect(unconfirmed).toHaveLength(1)
    finish()
    // Al confirmarla se borra.
    expect(await sent).toMatchObject({ estado: 'registrada' })
    expect(unconfirmed).toEqual([])
  })

  it('si no se puede anotar para seguir buscándola, no la manda', async () => {
    const { service, asked } = setup({ anotar: async () => Promise.reject(new Error('base cerrada')) })
    await service.form('1001', '90001')

    await expect(service.send(pedido, RUTA, real())).rejects.toThrow('base cerrada')
    expect(asked.filter((a) => a.startsWith('deliver'))).toEqual([])
  })

  it('si el freno no la deja salir, no queda anotada', async () => {
    const { service, unconfirmed } = setup({ deliver: async () => Promise.reject(new MielError('braked', 'Freno de emergencia activado')) })
    await service.form('1001', '90001')

    await expect(service.send(pedido, RUTA, real())).rejects.toThrow(/Freno/)
    expect(unconfirmed).toEqual([])
  })

  it('si no se puede comprobar, lo dice con el motivo', async () => {
    const { service } = setup({ after: async () => Promise.reject(new MielError('network', 'No se pudo conectar con MIeL')) })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({
      estado: 'sinConfirmar',
      detalle: 'MIeL recibió el archivo, pero no se pudo comprobar que figure: No se pudo conectar con MIeL'
    })
  })

  it('si el freno no la deja salir, no se mandó nada', async () => {
    const { service } = setup({ deliver: async () => Promise.reject(new BrakeError('Freno de emergencia activado: MIeL caído')) })
    await service.form('1001', '90001')

    await expect(service.send(pedido, RUTA, real())).rejects.toBeInstanceOf(BrakeError)
  })

  it.each([
    ['sin haber leído el formulario', {}, false, /Primero hay que leer/],
    ['si MIeL ya no muestra el formulario', { form: (() => { let n = 0; return () => (n++ === 0 ? FORM : null) })() }, true, /ya no muestra el formulario/],
    ['si el archivo cambió desde que se eligió', { file: new Uint8Array([1, 2]) }, true, /El archivo cambió/],
    ['si el modo simulación cambió mientras se confirmaba', { simulation: true }, true, /modo simulación cambió/]
  ])('no manda nada %s', async (_caso, options, read, message) => {
    const { service, asked } = setup(options)
    if (read) await service.form('1001', '90001')

    await expect(service.send(pedido, RUTA, real())).rejects.toThrow(message)
    expect(asked.some((a) => a.startsWith('deliver'))).toBe(false)
  })

  it('en modo simulación hace todo menos el envío', async () => {
    const { service, asked } = setup({ simulation: true })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, { token: 'a', simulada: true })).toMatchObject({ estado: 'simulada', comprobante: { simulada: true } })
    expect(asked).toEqual(['form 1001/90001'])
  })
})

async function waitFor(condition: () => boolean) {
  for (let i = 0; i < 100 && !condition(); i++) await new Promise((resolve) => setTimeout(resolve, 1))
  expect(condition()).toBe(true)
}

describe('mismo archivo', () => {
  it.each([
    ['TP 1 – Pérez.pdf', 'TP_1_-_Perez.pdf', true],
    ['Guía 2.PDF', 'guia2.pdf', true],
    ['tp1.pdf', 'tp2.pdf', false],
    ['tp.pdf', 'tp.zip', false]
  ])('%s y %s: %s', (enMiel, elegido, same) => {
    expect(sameFile(enMiel, elegido)).toBe(same)
  })
})
