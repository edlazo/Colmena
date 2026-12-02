import { app, dialog } from 'electron'
import { autoUpdater } from 'electron-updater'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { handOver, installDir, launchExe, OLD_SHORTCUT, openedFile, readHandover, retire, runInstaller, startsWithWindows, waitForUpdate, type Handover } from './relevo'

// Solo la app instalada puede traer el relevo. Si no, es la de siempre.
const handover = app.isPackaged ? readHandover(process.resourcesPath) : null
if (handover) void runHandover(handover)
else void import('./index')

async function runHandover(handover: Handover): Promise<void> {
  await app.whenReady()
  const local = process.env['LOCALAPPDATA'] ?? join(app.getPath('home'), 'AppData', 'Local')
  const dir = installDir(local, handover)
  const desktop = app.getPath('desktop')
  const menu = join(app.getPath('appData'), 'Microsoft', 'Windows', 'Start Menu', 'Programs', 'Colmena')
  try {
    await handOver(
      {
        installedExe: () => {
          const exe = join(dir, handover.exe)
          return existsSync(exe) ? exe : null
        },
        startsWithWindows: () => startsWithWindows(),
        hasDesktopShortcut: () => existsSync(join(desktop, OLD_SHORTCUT)),
        lock: () => app.requestSingleInstanceLock(),
        unlock: () => app.releaseSingleInstanceLock(),
        install: (args) => runInstaller(handover, args, dir),
        launch: (exe, args) => launchExe(exe, args, openedFile(local, handover)),
        retire: () => retire([desktop, menu]),
        askRetry: async () => {
          const { response } = await dialog.showMessageBox({
            type: 'warning',
            message: 'No se pudo abrir la versión nueva de Colmena',
            detail: 'Tus datos están como los dejaste. Si al reintentar sigue igual, volvé a abrir Colmena en un rato: busca sola una versión que lo arregle.',
            buttons: ['Reintentar', 'Salir'],
            defaultId: 0,
            cancelId: 1
          })
          return response === 0
        },
        update: () => waitForUpdate(autoUpdater)
      },
      process.argv.includes('--oculta')
    )
  } catch (err) {
    console.error('No se pudo hacer el relevo', err)
  }
  // Con una versión nueva bajada, se instala al salir.
  app.quit()
}
