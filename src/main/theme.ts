import { nativeTheme } from 'electron'
import { readFileSync, writeFileSync } from 'node:fs'
import { IpcChannel, isTheme } from '../shared/api'
import type { Ipc } from './ipc'

/**
 * El modo claro u oscuro que se elige en Cuenta. Va en un archivo de texto aparte: no es un
 * dato de la cuenta y queda aunque se cierre sesión. Se aplica antes de abrir la ventana, así
 * no hay un destello del otro modo.
 */
export function registerThemeIpc(file: string, ipc: Ipc): void {
  try {
    const saved = readFileSync(file, 'utf8').trim()
    if (isTheme(saved)) nativeTheme.themeSource = saved
  } catch {
    // Todavía no se eligió: sigue el modo de Windows.
  }

  ipc.handle(IpcChannel.themeGet, () => nativeTheme.themeSource)
  ipc.handle(IpcChannel.themeSet, (value) => {
    if (!isTheme(value)) throw new Error('Modo inválido')
    nativeTheme.themeSource = value
    writeFileSync(file, value)
    return value
  })
}
