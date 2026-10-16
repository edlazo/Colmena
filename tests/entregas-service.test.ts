import { describe, expect, it } from 'vitest'
import { EntregasService } from '../src/core/entregas/entregas-service'
import { NotLoggedInError } from '../src/core/miel/pages'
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
