import { app, BrowserWindow, shell } from 'electron'
import { join } from 'node:path'
import { AuthService } from '../core/auth/auth-service'
import { MielClient } from '../core/miel/client'
import { FileCredentialStore } from './credential-store'
import { EncryptedFile } from './encrypted-file'
import { registerIpc } from './ipc'
import { ElectronMielSession } from './miel-session'

const MIEL_URL = 'https://miel.unlam.edu.ar'

let mainWindow: BrowserWindow | null = null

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

if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  app.on('second-instance', () => {
    if (!mainWindow) return
    if (mainWindow.isMinimized()) mainWindow.restore()
    mainWindow.focus()
  })

  void app.whenReady().then(() => {
    const userData = app.getPath('userData')
    const session = new ElectronMielSession(MIEL_URL, new EncryptedFile(join(userData, 'sesion.bin')))
    const credentials = new FileCredentialStore(new EncryptedFile(join(userData, 'credenciales.bin')))
    const auth = new AuthService(new MielClient(session), session, credentials)

    registerIpc(auth, () => mainWindow)
    createWindow()
    void auth.resume()

    app.on('activate', () => {
      if (BrowserWindow.getAllWindows().length === 0) createWindow()
    })
  })

  app.on('window-all-closed', () => app.quit())
}
