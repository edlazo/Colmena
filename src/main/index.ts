import { app, BrowserWindow, dialog, nativeTheme, Notification, powerMonitor, shell, type Tray } from 'electron'
import { autoUpdater } from 'electron-updater'
import { join } from 'node:path'
import { AuthService } from '../core/auth/auth-service'
import { Brake } from '../core/brake/brake'
import { BrakedSession } from '../core/brake/braked-session'
import { DatabaseAccountData } from '../core/db/account-data'
import type { AppDatabase } from '../core/db/database'
import { MielStore } from '../core/db/miel-store'
import { ReminderStore } from '../core/db/reminders'
import { DatabaseRequestLog } from '../core/db/request-log'
import { DatabaseSyncHistory } from '../core/db/sync-history'
import { MielClient } from '../core/miel/client'
import { MaterialDownloader } from '../core/material/downloader'
import { MaterialService } from '../core/material/material-service'
import { MaterialSync } from '../core/material/material-sync'
import { MaterialOpener } from '../core/material/opener'
import { MateriasService } from '../core/materias/materias-service'
import { NotificationPlanner } from '../core/notifications/planner'
import { Notifier } from '../core/notifications/notifier'
import { NotificationStore } from '../core/notifications/store'
import { PanelService } from '../core/panel/panel-service'
import { RemindersService } from '../core/reminders/reminders-service'
import type { MielSession } from '../core/miel/session'
import { SyncRound } from '../core/sync/round'
import { SyncSchedule } from '../core/sync/schedule'
import { SyncLoop } from '../core/sync/sync-loop'
import { alsoInWindows } from '../renderer/src/view/notifications'
import { IpcChannel } from '../shared/api'
import type { AuthState, SitioMiel } from '../shared/auth'
import type { AppSection } from '../shared/notifications'
import { FileBrakeStore } from './brake-store'
import { captureSamples } from './capture'
import { FileCredentialStore } from './credential-store'
import { openAppDatabase } from './database'
import { EncryptedFile } from './encrypted-file'
import { FileStorage } from './file-storage'
import { createIpc, registerIpc } from './ipc'
import { registerNotificationsIpc } from './notifications-ipc'
import { registerPanelIpc } from './panel-ipc'
import { registerRemindersIpc } from './reminders-ipc'
import { DiskMaterialFiles } from './material-files'
import { pdfTextInWorker } from './pdf-text-in-worker'
import { declareMaterialScheme, registerMaterialIpc, registerMaterialProtocol } from './material-ipc'
import { registerMateriasIpc } from './materias-ipc'
import { registerEntregasIpc } from './entregas-ipc'
import { registerCalendarIpc } from './calendar-ipc'
import { googleLogin } from './google-login'
import { CalendarService } from '../core/calendar/calendar-service'
import { CalendarSync } from '../core/calendar/calendar-sync'
import { GoogleAuth, parseAccount } from '../core/calendar/google-auth'
import { GoogleCalendarClient } from '../core/calendar/google-calendar'
import { EntregasService } from '../core/entregas/entregas-service'
import { EntregasPendientes } from '../core/entregas/pendientes'
import { copyOldUserData } from './old-user-data'
import { SimulationSetting } from './simulation'
import { registerThemeIpc } from './theme'
import { UpdateService } from './updates'
import { registerUpdatesIpc } from './updates-ipc'
import { ElectronMielSession } from './miel-session'
import { createTray } from './tray'

/** Los dos MIeL: el de la carrera y el del curso de ingreso. Es el mismo sistema en otra dirección. */
const MIEL_SITES: Record<SitioMiel, string> = {
  miel: 'https://miel.unlam.edu.ar',
  ingreso: 'https://mielingreso.unlam.edu.ar'
}

/** Cuánto se espera, al salir, a que termine la vuelta en curso y se cierre la base. */
const QUIT_TIMEOUT_MS = 10_000

/** Lo más que se espera, al salir, a que termine de subir una entrega que sigue avanzando. */
const UPLOAD_QUIT_MAX_MS = 5 * 60_000

/**
 * En desarrollo, `MIEL_BASE_URL` apunta la app a un MIeL falso en esta PC
 * (ver `scripts/fake-miel.mjs`) para probar sin tocar el sitio real.
 */
function resolveBaseUrl(): { url: string; fake: boolean } {
  const override = process.env['MIEL_BASE_URL']
  if (!override || app.isPackaged) return { url: MIEL_SITES.miel, fake: false }
  const parsed = new URL(override)
  if (parsed.hostname !== 'localhost' && parsed.hostname !== '127.0.0.1') {
    throw new Error('MIEL_BASE_URL solo acepta un servidor de pruebas local')
  }
  return { url: parsed.origin, fake: true }
}

const miel = resolveBaseUrl()
/** La dirección de cada MIeL. Contra el MIeL falso, los dos son el mismo servidor de pruebas. */
const siteUrl = (sitio: SitioMiel): string => (miel.fake ? miel.url : MIEL_SITES[sitio])
// Las pruebas contra el MIeL falso no comparten datos con la cuenta real.
if (miel.fake) app.setPath('userData', `${app.getPath('userData')} (pruebas)`)

// Antes de que Electron cree la carpeta de datos: si es la primera vez, se traen los de Notificador Universitario.
try {
  copyOldUserData(app.getPath('userData'))
} catch (err) {
  console.error('No se pudieron copiar los datos de Notificador Universitario', err)
}

let mainWindow: BrowserWindow | null = null
let database: AppDatabase | null = null
let sync: SyncLoop | null = null
/** Al salir se espera la entrega que esté saliendo: cortarla deja un archivo a medio subir. */
let entregas: EntregasService | null = null
/** Lo que se guarda al salir, después de frenar la sincronización y antes de cerrar la base. */
const closeHooks: (() => Promise<void>)[] = []
let tray: Tray | null = null
/** Se llama al esconder la ventana con la X: desde ahí cuenta "mientras no estabas". */
let onHide: (() => void) | null = null
/** Se está saliendo de verdad (Salir, o Windows apagándose): la ventana ya no se esconde. */
let quitting = false

/**
 * Al arrancar con Windows, la app abre junto al reloj, sin mostrar la ventana. La entrada de
 * arranque la escribe el instalador si se marca "Iniciar Colmena con Windows" (build/installer.nsh).
 */
const START_HIDDEN_ARG = '--oculta'
const startHidden = process.argv.includes(START_HIDDEN_ARG)

// Windows identifica los avisos de la app por este nombre.
if (process.platform === 'win32') app.setAppUserModelId(app.isPackaged ? 'ar.colmena.notificador' : process.execPath)

/** El ícono de Colmena: el de la ventana, la barra de tareas y los avisos de Windows. */
const APP_ICON = join(app.getAppPath(), 'resources', 'icono.png')

/** Avisa a la ventana que la persona dejó de mirarla: una cuenta para deshacer se cancela. */
const windowAway = (): void => mainWindow?.webContents.send(IpcChannel.entregasWindowAway)

function showWindow(): void {
  if (!mainWindow) return createWindow()
  if (mainWindow.isMinimized()) mainWindow.restore()
  mainWindow.show()
  mainWindow.focus()
}

/** Aviso de Windows; al tocarlo se abre la ventana. */
/**
 * Aviso de Windows, con el ícono de Colmena; al tocarlo se abre la ventana. Windows no deja
 * poner botones sin registrar la app como servidor de avisos: las acciones están en la app.
 */
function notify(title: string, body: string, section: AppSection | null = null): void {
  if (!Notification.isSupported()) return
  const notice = new Notification({ title, body, icon: APP_ICON })
  notice.on('click', () => {
    showWindow()
    if (section) mainWindow?.webContents.send(IpcChannel.appNavigate, section)
  })
  notice.show()
}

/** ¿La ventana está a la vista y es la que usa la persona? */
function windowFocused(): boolean {
  return Boolean(mainWindow && !mainWindow.isDestroyed() && mainWindow.isVisible() && mainWindow.isFocused())
}

/** Cada cuánto se revisa si se acerca una entrega (los avisos de 3 días, 1 día y 3 horas). */
const DUE_CHECK_MS = 60_000

function createWindow(): void {
  mainWindow = new BrowserWindow({
    width: 1280,
    height: 800,
    minWidth: 1024,
    minHeight: 640,
    show: false,
    autoHideMenuBar: true,
    title: 'Colmena',
    // En la app instalada el ícono del .exe lo pone el instalador; en desarrollo sería el de Electron.
    icon: APP_ICON,
    // El fondo de la ventana mientras carga la interfaz: el de cada modo, sin destellos.
    backgroundColor: nativeTheme.shouldUseDarkColors ? '#0B1813' : '#F4FAF4',
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false
    }
  })

  mainWindow.on('ready-to-show', () => {
    if (!startHidden) mainWindow?.show()
  })
  // Como Discord: cerrar la ventana la esconde y la app sigue junto al reloj, sincronizando y
  // avisando. Para salir del todo está "Salir" en el menú del ícono.
  mainWindow.on('close', (event) => {
    if (quitting) return
    event.preventDefault()
    mainWindow?.hide()
    onHide?.()
  })
  // La ventana tapada por otra no cuenta: esconderla o minimizarla, sí (y bloquear o suspender la PC, más abajo).
  mainWindow.on('hide', windowAway)
  mainWindow.on('minimize', windowAway)
  mainWindow.on('closed', () => {
    mainWindow = null
  })

  // La ventana solo muestra la interfaz propia; los enlaces a MIeL se abren en el navegador.
  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    if (Object.values(MIEL_SITES).some((site) => url.startsWith(`${site}/`))) void shell.openExternal(url)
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
      ...(['mensaje', 'tema'] as const).flatMap((kind) => {
        const item = report.abiertos[kind]
        return item ? [`Se abrió el ${kind} ${item.id}${item.yaLeido ? ', que ya estaba leído.' : ': quedó marcado como leído.'}`] : []
      }),
      '',
      'Ya podés cerrar la app.'
    ]
    await dialog.showMessageBox({ message: 'Captura de muestras terminada', detail: detail.join('\n') })
  } catch (err) {
    dialog.showErrorBox('Captura de muestras', err instanceof Error ? err.message : String(err))
  }
}

declareMaterialScheme()

if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  // Abrir Colmena de nuevo (por ejemplo desde el menú Inicio) muestra la ventana que ya corre.
  app.on('second-instance', () => {
    if (mainWindow) showWindow()
  })

  void app
    .whenReady()
    .then(async () => {
      const userData = app.getPath('userData')
      database = await openAppDatabase({
        storage: new FileStorage(join(userData, 'datos.db')),
        keyFile: new EncryptedFile(join(userData, 'clave-datos.bin'))
      })
      // Toda petición a MIeL pasa por el freno de emergencia y queda anotada en el registro.
      let warnedSave = false
      const brake = await Brake.open(new FileBrakeStore(new EncryptedFile(join(userData, 'freno.bin'))), {
        onSaveError: (err) => {
          console.error('No se pudo guardar el estado del freno de emergencia', err)
          if (warnedSave) return
          warnedSave = true
          notify(
            'No se pudo guardar el freno de emergencia',
            'Si la app se reinicia, puede volver a hacer pedidos aunque esté detenida.'
          )
        }
      })
      const requestLog = new DatabaseRequestLog(database)
      const credentials = new FileCredentialStore(new EncryptedFile(join(userData, 'credenciales.bin')))
      // La sesión arranca apuntando al MIeL de la cuenta guardada; al entrar con otra, cambia.
      const mielSession = new ElectronMielSession(siteUrl((await credentials.load())?.sitio ?? 'miel'), new EncryptedFile(join(userData, 'sesion.bin')))
      const session = new BrakedSession(mielSession, brake, requestLog)
      const client = new MielClient(session)
      // Antes de borrar los datos de la cuenta (cerrar sesión, o entrar con otro usuario), se
      // desconecta Google y se borra su calendario: si no, el de la cuenta anterior sigue avisando.
      // El material bajado también es de la cuenta: se corta la bajada y se borra la carpeta.
      const beforeWipe = async () => {
        await materialSync.wipe().catch((err: unknown) => console.error('No se pudo borrar el material', err))
        await calendar.disconnect().catch((err: unknown) => console.error('No se pudo desconectar Google Calendar', err))
      }
      const auth = new AuthService(client, session, credentials, new DatabaseAccountData(database, beforeWipe), (sitio) =>
        mielSession.setOrigin(siteUrl(sitio))
      )

      const reminders = new ReminderStore(database)
      // El cliente de Google sale de .env.local al armar la app; sin él, Google Calendar no aparece.
      const { MAIN_VITE_GOOGLE_CLIENT_ID: googleId, MAIN_VITE_GOOGLE_CLIENT_SECRET: googleSecret } = import.meta.env
      const googleClient = googleId && googleSecret ? { id: googleId, secret: googleSecret } : null
      const googleFile = new EncryptedFile(join(userData, 'google.bin'))
      const googleAuth = googleClient
        ? new GoogleAuth(googleClient, {
            load: async () => parseAccount(await googleFile.read()),
            save: (account) => (account ? googleFile.write(JSON.stringify(account)) : googleFile.remove())
          })
        : null
      const calendar = new CalendarService({
        auth: googleAuth,
        // El id del calendario va junto al permiso, en google.bin.
        sync: new CalendarSync(database, new GoogleCalendarClient(() => googleAuth!.accessToken()), {
          get: async () => (await googleAuth?.account())?.calendarId ?? null,
          set: async (calendarId) => googleAuth?.update({ calendarId })
        }),
        login: (signal) => googleLogin(googleClient!, googleAuth!, (url) => shell.openExternal(url), signal)
      })
      // Un recordatorio que la persona carga o cambia llega a Google Calendar enseguida, sin esperar la vuelta.
      reminders.onChange(() => void calendar.syncNow())
      const panel = new PanelService(database, reminders)
      onHide = () => void panel.recordClose()
      // Al salir con la ventana escondida queda el momento en que se escondió: lo de después no se vio.
      closeHooks.push(() => (mainWindow?.isVisible() ? panel.recordClose() : Promise.resolve()))
      const materias = new MateriasService(database)
      const material = new MaterialService(
        database,
        () => materialSync.current(),
        (comisionId, name) => materialTexts.readText(comisionId, name)
      )
      const notifications = new NotificationStore(database)
      const notifier = new Notifier({
        db: database,
        store: notifications,
        planner: new NotificationPlanner(database),
        show: (notice) => {
          // Con la ventana al frente, un aviso en la app; las novedades no se repiten en Windows.
          const focused = windowFocused()
          if (focused) mainWindow?.webContents.send(IpcChannel.notificationsToast, notice)
          const section = notice.resumen ? 'notificaciones' : notice.tipo === 'material' ? 'material' : 'panel'
          if (alsoInWindows(notice.tipo, focused)) notify(notice.titulo, notice.cuerpo, section)
        }
      })
      const mielStore = new MielStore(database)
      const pendientes = new EntregasPendientes(database)
      const round = new SyncRound({
        pages: client,
        store: mielStore,
        ensureSession: async () => (await auth.resume()).status === 'signedIn',
        practicasDue: () => pendientes.comisiones()
      })
      const materialFiles = new DiskMaterialFiles(join(userData, 'material'))
      // El texto de los PDF, para la búsqueda: aparte, para no mezclarlo con el material.
      const materialTexts = new DiskMaterialFiles(join(userData, 'material-texto'))
      const materialSync = new MaterialSync({
        downloader: new MaterialDownloader({
          db: database,
          client,
          files: materialFiles,
          ensureSession: async () => (await auth.resume()).status === 'signedIn',
          texts: { files: materialTexts, extract: pdfTextInWorker }
        }),
        files: materialFiles,
        roundRunning: () => loop.getState().status === 'running',
        requestsToday: () => brake.requestsToday(),
        roundRoom: () => brake.roundRoom(),
        onChange: () => material.changed(),
        onLoaded: (comisionIds) => void notifier.materialLoaded(comisionIds)
      })
      const loop = new SyncLoop({
        schedule: new SyncSchedule(),
        history: new DatabaseSyncHistory(database),
        // En desarrollo contra el MIeL real solo se sincroniza con el botón, salvo con `npm run dev:auto`.
        automatic: app.isPackaged || miel.fake || process.env['MIEL_SINCRONIZAR'] === '1',
        round: async (signal) => {
          // Sin conexión al abrir la app, la sesión se vuelve a intentar en cada vuelta.
          if (auth.getState().status !== 'signedIn' && (await auth.resume()).status !== 'signedIn') {
            throw new Error('No hay una sesión iniciada en MIeL')
          }
          brake.beginRound()
          requestLog.hold()
          try {
            await round.run(signal)
          } finally {
            // Lo nuevo del material va dentro de la vuelta: cuenta para sus límites.
            if (!signal.aborted) await materialSync.downloadNew(signal)
            await brake.endRound()
            await requestLog.flush()
            // También si falló alguna sección: lo que sí se leyó ya puede traer plazos.
            if (!signal.aborted) {
              await reminders.refresh()
              panel.changed()
              auth.refreshNombre()
              materias.changed()
              material.changed()
              // La primera bajada de cada materia corre aparte, después de la vuelta.
              void materialSync.afterRound()
              await notifier.afterRound()
              // No se espera: Google no tiene que demorar la vuelta, y un error queda en Cuenta.
              void calendar.syncNow()
              // Las entregas que no se pudieron confirmar y ya figuran en el historial guardado.
              try {
                for (const entrega of await pendientes.check()) await notifier.registered(entrega)
              } catch (err) {
                console.error('No se pudieron revisar las entregas sin confirmar', err)
              }
            }
          }
        }
      })

      // Un rechazo de las credenciales guardadas activa el freno: repetir el intento podría
      // bloquear la cuenta. Uno escrito a mano no: los intentos manuales ya cuentan para el
      // límite de inicios de sesión por hora, y un error de tipeo no obliga a tocar "Reanudar".
      auth.onChange((state) => {
        if (state.status === 'rejected' && !state.manual) {
          void brake.trip('MIeL rechazó el usuario o la contraseña guardados.')
        }
        if (state.status === 'blocked') void brake.trip('MIeL informó que el usuario está bloqueado.')
      })
      let previous = brake.getState()
      brake.onChange((state) => {
        if (state.status === 'stopped' && previous.status !== 'stopped') void notifier.brakeTripped(state.motivo, state.since)
        // Al reanudar, si la sesión había quedado sin conexión, se vuelve a intentar.
        if (state.status === 'running' && previous.status !== 'running' && auth.getState().status === 'offline') {
          void auth.resume()
        }
        previous = state
      })

      // La captura de muestras hace sus propias peticiones: no se mezcla con la sincronización.
      const capturing = !app.isPackaged && Boolean(process.env['MIEL_CAPTURAR'])
      if (!capturing) {
        auth.onChange((state) => {
          if (state.status === 'signedIn' || state.status === 'offline') loop.start()
          else if (state.status !== 'signingIn') {
            void loop.stop()
            void materialSync.stop()
          }
        })
        powerMonitor.on('resume', () => {
          loop.refresh()
          void notifier.tick()
        })
        // Los avisos de entregas cercanas no dependen de MIeL: salen aunque la sincronización esté en pausa.
        setInterval(() => void notifier.tick(), DUE_CHECK_MS).unref()
        void notifier.tick()
      }
      sync = loop

      // Bloquear la PC o suspenderla también es dejar de mirar: una entrega no sale sin que la vean.
      powerMonitor.on('lock-screen', windowAway)
      powerMonitor.on('suspend', windowAway)

      const ipc = createIpc(() => mainWindow)
      registerIpc(auth, loop, brake, ipc)
      registerPanelIpc(panel, () => mielSession.origin, ipc)
      registerRemindersIpc(new RemindersService(database, reminders, panel), ipc)
      registerMateriasIpc(materias, ipc)
      const materialOpener = new MaterialOpener({
        db: database,
        files: materialFiles,
        desktop: shell,
        downloadNow: (comisionId, id) => materialSync.downloadNow(comisionId, id),
        markOpened: (comisionId, id) => client.markOpened(comisionId, id),
        onChange: () => material.changed()
      })
      registerMaterialIpc(material, materialSync, materialOpener, ipc)
      registerMaterialProtocol(materialOpener)
      const simulation = new SimulationSetting(join(userData, 'simulacion.txt'))
      entregas = new EntregasService(client, async () => (await auth.resume()).status === 'signedIn', {
        simulation: () => simulation.get(),
        store: mielStore,
        // Como al terminar una vuelta: el recordatorio pasa a entregado y las pantallas se actualizan.
        onRegistered: async (entrega) => {
          await reminders.refresh()
          panel.changed()
          materias.changed()
          await notifier.registered(entrega)
        },
        pendientes
      })
      registerEntregasIpc(entregas, simulation, ipc)
      registerCalendarIpc(calendar, ipc)
      void calendar.start()
      registerNotificationsIpc(notifications, notifier, ipc)
      registerThemeIpc(join(userData, 'tema.txt'), ipc)
      // Solo la app instalada se actualiza: en desarrollo no hay versiones publicadas que buscar.
      const updates = new UpdateService({
        updater: app.isPackaged ? autoUpdater : null,
        current: app.getVersion(),
        // Instalar cierra la app: nunca en plena cuenta para deshacer ni con una entrega saliendo.
        delivering: () => entregas?.inProgress ?? false,
        onReady: (version) =>
          notify(`Colmena ${version} está lista`, 'Tocá "Actualizar" para instalarla, o se instala sola la próxima vez que salgas.')
      })
      registerUpdatesIpc(updates, ipc)
      updates.start()
      createWindow()
      tray = createTray({ brake, sync: loop, showWindow })
      const resumed = auth.resume()
      if (capturing) void resumed.then((state) => runCapture(state, session))

      app.on('activate', () => {
        if (BrowserWindow.getAllWindows().length === 0) createWindow()
      })
    })
    .catch((err: unknown) => {
      dialog.showErrorBox(
        'No se pudo abrir Colmena',
        err instanceof Error ? err.message : String(err)
      )
      app.quit()
    })

  app.on('window-all-closed', () => app.quit())

  // Antes de salir se frena la sincronización, se espera la vuelta en curso y se termina de
  // guardar la base de datos.
  app.on('before-quit', (event) => {
    quitting = true
    if (!database) return
    event.preventDefault()
    const closing = database
    database = null
    // Una entrega en camino se espera entera antes de cerrar nada: cortarla deja un archivo a
    // medio subir. Si MIeL no responde tiene su propio límite, y si avanza muy despacio, este tope.
    const sending = Promise.race([entregas?.idle(), new Promise<void>((resolve) => setTimeout(resolve, UPLOAD_QUIT_MAX_MS))])
    const tidy = sending
      .then(() => sync?.stop())
      .then(() => Promise.allSettled(closeHooks.map((hook) => hook())))
      .then(() => closing.close())
    // Salir nunca queda colgado: si cerrar tarda demasiado, se sale igual. La base se
    // guarda aparte y se renombra al final, así que cortar a mitad no la deja rota.
    const limit = sending.then(() => new Promise<void>((resolve) => setTimeout(resolve, QUIT_TIMEOUT_MS)))
    void Promise.race([tidy, limit])
      .catch((err: unknown) => console.error('Error al cerrar la app', err))
      .finally(() => app.exit(0))
  })
}
