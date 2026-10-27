import { describe, expect, it } from 'vitest'
import { ipcMessage } from '../src/renderer/src/view/ipc'

describe('ipcMessage', () => {
  it('saca lo que agrega Electron al pasar el error del proceso principal', () => {
    expect(ipcMessage(new Error("Error invoking remote method 'material:open': Error: Todavía no se puede abrir."))).toBe('Todavía no se puede abrir.')
    expect(ipcMessage(new Error("Error invoking remote method 'entregas:send': MIeL no respondió"))).toBe('MIeL no respondió')
  })

  it('un error que no viene de Electron queda como está', () => {
    expect(ipcMessage(new Error('Sin conexión'))).toBe('Sin conexión')
    expect(ipcMessage('texto')).toBe('texto')
  })
})
