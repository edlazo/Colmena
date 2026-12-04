import { describe, expect, it } from 'vitest'
import { IpcChannel } from '../src/shared/api'
import { createTauriApi, tauriCommand, type TauriBridge } from '../src/renderer/src/view/tauri-api'

/** Un Tauri de mentira: anota cada comando y deja disparar eventos a mano. */
function fakeBridge(reply: unknown = null) {
  const calls: { command: string; args?: Record<string, unknown> | Uint8Array; options?: { headers: Record<string, string> } }[] = []
  const handlers = new Map<string, ((event: { payload: unknown }) => void)[]>()
  const pending: (() => void)[] = []
  let unlistened = 0
  const bridge: TauriBridge = {
    invoke: async <T>(command: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }) => {
      calls.push(args === undefined ? { command } : options === undefined ? { command, args } : { command, args, options })
      return reply as T
    },
    listen: <T>(event: string, handler: (event: { payload: T }) => void) =>
      new Promise<() => void>((resolve) => {
        const list = handlers.get(event) ?? []
        list.push(handler as (event: { payload: unknown }) => void)
        handlers.set(event, list)
        // Tauri anota el evento después: la promesa se resuelve cuando la prueba lo decide.
        pending.push(() =>
          resolve(() => {
            unlistened++
            handlers.set(event, (handlers.get(event) ?? []).filter((h) => h !== handler))
          })
        )
      })
  }
  return {
    bridge,
    calls,
    emit: (event: string, payload: unknown) => handlers.get(event)?.forEach((h) => h({ payload })),
    settle: async () => {
      pending.splice(0).forEach((resolve) => resolve())
      await Promise.resolve()
    },
    unlistened: () => unlistened
  }
}

describe('tauriCommand', () => {
  it('pasa el canal a un nombre de comando de Rust', () => {
    expect(tauriCommand(IpcChannel.authGetState)).toBe('auth_get_state')
    expect(tauriCommand(IpcChannel.reminderMarkDelivered)).toBe('reminder_mark_delivered')
    expect(tauriCommand(IpcChannel.themeSet)).toBe('theme_set')
    expect(tauriCommand(IpcChannel.materialOpenOutside)).toBe('material_open_outside')
  })

  it('da un nombre válido y distinto para cada canal', () => {
    const commands = Object.values(IpcChannel).map(tauriCommand)
    for (const command of commands) expect(command).toMatch(/^[a-z][a-z_]*$/)
    expect(new Set(commands).size).toBe(commands.length)
  })
})

describe('createTauriApi', () => {
  it('llama al comando del canal con los argumentos por nombre', async () => {
    const fake = fakeBridge()
    const api = createTauriApi(fake.bridge)
    await api.auth.getState()
    await api.auth.signIn('ana', 'secreto', 'ingreso')
    await api.reminders.edit(7, { titulo: 'TP 1' } as never)
    await api.material.open('c1', 'm2')
    await api.theme.set('dark')
    expect(fake.calls).toEqual([
      { command: 'auth_get_state' },
      { command: 'auth_sign_in', args: { usuario: 'ana', clave: 'secreto', sitio: 'ingreso' } },
      { command: 'reminder_edit', args: { id: 7, datos: { titulo: 'TP 1' } } },
      { command: 'material_open', args: { comisionId: 'c1', id: 'm2' } },
      { command: 'theme_set', args: { theme: 'dark' } }
    ])
  })

  it('devuelve lo que responde Rust', async () => {
    const state = { status: 'signedOut', detalle: 'todavía no' }
    await expect(createTauriApi(fakeBridge(state).bridge).auth.getState()).resolves.toEqual(state)
  })

  it('pasa cada aviso del evento del canal a quien escucha', async () => {
    const fake = fakeBridge()
    const seen: unknown[] = []
    createTauriApi(fake.bridge).auth.onChange((state) => seen.push(state))
    await fake.settle()
    fake.emit('auth:changed', { status: 'signingIn', usuario: 'ana' })
    expect(seen).toEqual([{ status: 'signingIn', usuario: 'ana' }])
  })

  it('deja de escuchar aunque se pida antes de que Tauri anote el evento', async () => {
    const fake = fakeBridge()
    const seen: unknown[] = []
    const stop = createTauriApi(fake.bridge).panel.onChange(() => seen.push('cambió'))
    stop()
    fake.emit('panel:changed', null)
    await fake.settle()
    fake.emit('panel:changed', null)
    expect(seen).toEqual([])
    expect(fake.unlistened()).toBe(1)
  })

  it('deja de escuchar después de anotado', async () => {
    const fake = fakeBridge()
    const seen: unknown[] = []
    const stop = createTauriApi(fake.bridge).notifications.onNavigate((section) => seen.push(section))
    await fake.settle()
    fake.emit('app:navigate', 'panel')
    stop()
    fake.emit('app:navigate', 'cuenta')
    expect(seen).toEqual(['panel'])
    expect(fake.unlistened()).toBe(1)
  })

  it('manda el archivo entero como cuerpo y el pedido, el nombre y la confirmación como cabeceras', async () => {
    const fake = fakeBridge({ estado: 'simulada' })
    const pedido = { comisionId: '1001', practicaId: '90001', docente: '0', grupo: null, mensaje: 'Va la ñ.' }
    const envio = { token: '0f8e5c1a-3b2d-4c6e-9a7b-1d2e3f4a5b6c', simulada: true }

    const resultado = await createTauriApi(fake.bridge).entregas.send(pedido, new File([new Uint8Array([37, 80, 68, 70])], 'TP 1 – Pérez.pdf'), envio)

    expect(resultado).toEqual({ estado: 'simulada' })
    expect(fake.calls).toEqual([
      {
        command: 'entregas_send',
        args: new Uint8Array([37, 80, 68, 70]),
        options: {
          headers: {
            pedido: encodeURIComponent(JSON.stringify(pedido)),
            archivo: 'TP%201%20%E2%80%93%20P%C3%A9rez.pdf',
            envio: encodeURIComponent(JSON.stringify(envio))
          }
        }
      }
    ])
  })

  it('manda a Rust los pedidos para escribir mensajes como argumentos por nombre', async () => {
    const fake = fakeBridge()
    const api = createTauriApi(fake.bridge)
    const respuesta = { comisionId: '1001', mensajeId: '70002', texto: 'Gracias.' }
    const mensaje = { comisionId: '1001', destinatario: { tipo: 'tutores', id: '0' } as const, asunto: 'Consulta', texto: 'Hola.' }

    await api.mensajes.teachers('1001')
    const token = '0f8e5c1a-3b2d-4c6e-9a7b-1d2e3f4a5b6c'

    await api.mensajes.reply(respuesta, token)
    await api.mensajes.compose(mensaje, token)

    expect(fake.calls).toEqual([
      { command: 'mensajes_teachers', args: { comisionId: '1001' } },
      { command: 'mensajes_reply', args: { pedido: respuesta, token } },
      { command: 'mensajes_compose', args: { pedido: mensaje, token } }
    ])
  })
})
