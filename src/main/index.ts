import { app, BrowserWindow, dialog, shell } from 'electron'
import { join } from 'node:path'
import { AuthService } from '../core/auth/auth-service'
import { DatabaseAccountData } from '../core/db/account-data'
import type { AppDatabase } from '../core/db/database'
import { MielClient } from '../core/miel/client'
import type { MielSession } from '../core/miel/session'
import type { AuthState } from '../shared/auth'
import { captureSamples } from './capture'
import { FileCredentialStore } from './credential-store'
import { openAppDatabase } from './database'
import { EncryptedFile } from './encrypted-file'
import { FileStorage } from './file-storage'
import { registerIpc } from './ipc'
import { ElectronMielSession } from './miel-session'

const MIEL_URL = 'https://miel.unlam.edu.ar'

/**
 * En desarrollo, `MIEL_BASE_URL` apunta la app a un MIeL falso en esta PC
 * (ver `scripts/fake-miel.mjs`) para probar sin tocar el sitio real.
 */
function resolveBaseUrl(): { url: string; fake: boolean } {
  const override = process.env['MIEL_BASE_URL']
  if (!override || app.isPackaged) return { url: MIEL_URL, fake: false }
  const parsed = new URL(override)
  if (parsed.hostname !== 'localhost' && parsed.hostname !== '127.0.0.1') {
    throw new Error('MIEL_BASE_URL solo acepta un servidor de pruebas local')
  }
  return { url: parsed.origin, fake: true }
}

const miel = resolveBaseUrl()
// Las pruebas contra el MIeL falso no comparten datos con la cuenta real.
if (miel.fake) app.setPath('userData', `${app.getPath('userData')} (pruebas)`)

let mainWindow: BrowserWindow | null = null
let database: AppDatabase | null = null

function createWindow(): void {
  mainWindow = new BrowserWindow({
    width: 960,
    height: 680,
    minWidth: 420,
    minHeight: 520,
    show: false,
    autoHideMenuBar: true,
    title: app.getName(),
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false
    }
  })

  mainWindow.on('ready-to-show', () => mainWindow?.show())
  mainWindow.on('closed', () => {
    mainWindow = null
  })

  // La ventana solo muestra la interfaz propia; los enlaces a MIeL se abren en el navegador.
  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    if (url.startsWith(`${MIEL_URL}/`)) void shell.openExternal(url)
    return { action: 'deny' }
  })
  mainWindow.webContents.on('will-navigate', (event, url) => {
    // Recargar la propia interfaz está permitido; ir a cualquier otra página, no.
    if (url !== mainWindow?.webContents.getURL()) event.preventDefault()
  })

  const devUrl = process.env['ELECTRON_RENDERER_URL']
  if (!app.isPackaged && devUrl) {
    void mainWindow.loadURL(devUrl)
  } else {
    void mainWindow.loadFile(join(__dirname, '../renderer/index.html'))
  }
}

/** Herramienta de desarrollo (`npm run capturar`): guarda páginas reales de MIeL en `muestras/`. */
async function runCapture(state: AuthState, session: MielSession): Promise<void> {
  if (state.status !== 'signedIn') {
    dialog.showErrorBox('Captura de muestras', 'Primero iniciá sesión en la app y después volvé a correr la captura.')
    return
  }

  const dir = join(process.cwd(), 'muestras')
  try {
    const report = await captureSamples({
      session,
      dir,
      comision: process.env['MIEL_CAPTURAR_COMISION'] || undefined
    })
    const detail = [
      `Se guardaron en ${dir}`,
      '',
      ...report.paginas.map((p) => `${p.nombre}: ${p.status}`),
      '',
      'Ya podés cerrar la app.'
    ]
    await dialog.showMessageBox({ message: 'Captura de muestras terminada', detail: detail.join('\n') })
  } catch (err) {
    dialog.showErrorBox('Captura de muestras', err instanceof Error ? err.message : String(err))
  }
}

if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  app.on('second-instance', () => {
    if (!mainWindow) return
    if (mainWindow.isMinimized()) mainWindow.restore()
    mainWindow.focus()
  })

  void app
    .whenReady()
    .then(async () => {
      const userData = app.getPath('userData')
      database = await openAppDatabase({
        storage: new FileStorage(join(userData, 'datos.db')),
        keyFile: new EncryptedFile(join(userData, 'clave-datos.bin'))
      })
      const session = new ElectronMielSession(miel.url, new EncryptedFile(join(userData, 'sesion.bin')))
      const credentials = new FileCredentialStore(new EncryptedFile(join(userData, 'credenciales.bin')))
      const auth = new AuthService(
        new MielClient(session),
        session,
        credentials,
        new DatabaseAccountData(database)
      )

      registerIpc(auth, () => mainWindow)
      createWindow()
      const resumed = auth.resume()
      if (!app.isPackaged && process.env['MIEL_CAPTURAR']) {
        void resumed.then((state) => runCapture(state, session))
      }

      app.on('activate', () => {
        if (BrowserWindow.getAllWindows().length === 0) createWindow()
      })
    })
    .catch((err: unknown) => {
      dialog.showErrorBox(
        'No se pudo abrir Notificador Universitario',
        err instanceof Error ? err.message : String(err)
      )
      app.quit()
    })

  app.on('window-all-closed', () => app.quit())

  // Antes de salir se espera a que termine de guardarse la base de datos.
  app.on('before-quit', (event) => {
    if (!database) return
    event.preventDefault()
    const closing = database
    database = null
    void closing.close().finally(() => app.quit())
  })
}
