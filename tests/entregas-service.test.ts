import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { EntregasService } from '../src/core/entregas/entregas-service'
import { BrakeError } from '../src/core/brake/brake'
import { NotLoggedInError } from '../src/core/miel/pages'
import { MielError } from '../src/core/miel/session'
import type { Upload } from '../src/core/miel/upload'
import type { FormularioDeEntrega } from '../src/shared/entregas'

const FORM: FormularioDeEntrega = { codPractica: '90001', docentes: [{ id: '0', nombre: 'Todos' }], grupal: false, grupos: [] }

/** Páginas de mentira: cada pedido devuelve lo siguiente de la lista, o lo lanza si es un error. */
function pages(...results: (FormularioDeEntrega | Error)[]) {
  const asked: string[] = []
  return {
    asked,
    deliveryForm: async (comisionId: string, practicaId: string) => {
      asked.push(`${comisionId}/${practicaId}`)
      const next = results.shift()!
      if (next instanceof Error) throw next
      return next
    },
    deliver: async () => {
      throw new Error('Estos tests no envían nada')
    }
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

  /** MIeL de mentira: el formulario siempre está y la entrega responde lo que se le cargue. */
  function setup(options: { deliver?: () => Promise<void>; simulation?: boolean; file?: Uint8Array; form?: () => FormularioDeEntrega | null } = {}) {
    const asked: string[] = []
    const uploads: Upload[] = []
    const file = options.file ?? new Uint8Array([37, 80, 68, 70])
    const service = new EntregasService(
      {
        deliveryForm: async (c, p) => (asked.push(`form ${c}/${p}`), options.form ? options.form() : FORM),
        deliver: async (c, upload) => {
          asked.push(`deliver ${c}`)
          uploads.push(upload)
          await (options.deliver ?? (async () => {}))()
        }
      },
      async () => true,
      {
        stat: async () => ({ size: 4, isFile: () => true }),
        readFile: async () => file,
        simulation: () => options.simulation ?? false,
        now: () => new Date(2026, 9, 17, 10, 5)
      }
    )
    return { service, asked, uploads }
  }

  it('relee el formulario y manda el archivo una vez, con los campos de MIeL', async () => {
    const { service, asked, uploads } = setup()
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toEqual({
      estado: 'enviada',
      comprobante: { fecha: '2026-10-17T10:05', archivo: 'tp.pdf', bytes: 4, simulada: false }
    })
    expect(asked).toEqual(['form 1001/90001', 'form 1001/90001', 'deliver 1001'])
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

  it('si falla después de salir, no reintenta: avisa que no se sabe si llegó', async () => {
    const { service, asked } = setup({ deliver: async () => Promise.reject(new MielError('network', 'MIeL no respondió en 60 segundos')) })
    await service.form('1001', '90001')

    expect(await service.send(pedido, RUTA, real())).toMatchObject({ estado: 'sinConfirmar', detalle: 'MIeL no respondió en 60 segundos' })
    expect(asked.filter((a) => a.startsWith('deliver'))).toHaveLength(1)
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

    expect(await service.send(pedido, RUTA, { token: 'a', simulada: true })).toMatchObject({ estado: 'enviada', comprobante: { simulada: true } })
    expect(asked).toEqual(['form 1001/90001'])
  })
})

async function waitFor(condition: () => boolean) {
  for (let i = 0; i < 100 && !condition(); i++) await new Promise((resolve) => setTimeout(resolve, 1))
  expect(condition()).toBe(true)
}
