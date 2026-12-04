import { IpcChannel, type AppApi } from '../../../shared/api'

/** Lo que se usa de `@tauri-apps/api`: se recibe de afuera para poder probarlo sin Tauri. */
export interface TauriBridge {
  /** Los argumentos van por nombre o, como en una entrega, como un cuerpo de bytes con cabeceras aparte. */
  invoke<T>(command: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>
  listen<T>(event: string, handler: (event: { payload: T }) => void): Promise<() => void>
}

type Channel = (typeof IpcChannel)[keyof typeof IpcChannel]

/** El comando de Rust de cada canal: `auth:getState` → `auth_get_state`. */
export function tauriCommand(channel: Channel): string {
  return channel.replace(':', '_').replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`)
}

/**
 * `window.app` en Colmena (Rust): cada método llama al comando de Rust de su canal, con los argumentos
 * por nombre, y cada aviso se escucha como evento con el nombre del canal. Un comando que todavía no
 * está en Rust rechaza la promesa con el mensaje de Tauri.
 */
export function createTauriApi(bridge: TauriBridge): AppApi {
  const call = <T>(channel: Channel, args?: Record<string, unknown>): Promise<T> =>
    bridge.invoke<T>(tauriCommand(channel), args)

  // `onChange` devuelve en el momento la función para dejar de escuchar; Tauri la da recién cuando se anotó.
  const subscribe = <T>(channel: Channel, listener: (payload: T) => void): (() => void) => {
    let stopped = false
    let unlisten: (() => void) | null = null
    void bridge
      .listen<T>(channel, (event) => {
        if (!stopped) listener(event.payload)
      })
      .then((stop) => {
        if (stopped) stop()
        else unlisten = stop
      })
    return () => {
      stopped = true
      unlisten?.()
    }
  }

  return {
    auth: {
      getState: () => call(IpcChannel.authGetState),
      signIn: (usuario, clave, sitio) => call(IpcChannel.authSignIn, { usuario, clave, sitio }),
      signOut: () => call(IpcChannel.authSignOut),
      retry: () => call(IpcChannel.authRetry),
      onChange: (listener) => subscribe(IpcChannel.authChanged, listener)
    },
    sync: {
      getState: () => call(IpcChannel.syncGetState),
      now: () => call(IpcChannel.syncNow),
      onChange: (listener) => subscribe(IpcChannel.syncChanged, listener)
    },
    brake: {
      getState: () => call(IpcChannel.brakeGetState),
      stop: () => call(IpcChannel.brakeStop),
      resume: () => call(IpcChannel.brakeResume),
      onChange: (listener) => subscribe(IpcChannel.brakeChanged, listener)
    },
    panel: {
      get: () => call(IpcChannel.panelGet),
      onChange: (listener) => subscribe(IpcChannel.panelChanged, () => listener())
    },
    reminders: {
      list: () => call(IpcChannel.reminderList),
      confirm: (id) => call(IpcChannel.reminderConfirm, { id }),
      discard: (id) => call(IpcChannel.reminderDiscard, { id }),
      acceptChange: (id) => call(IpcChannel.reminderAcceptChange, { id }),
      rejectChange: (id) => call(IpcChannel.reminderRejectChange, { id }),
      markDelivered: (id) => call(IpcChannel.reminderMarkDelivered, { id }),
      restore: (id) => call(IpcChannel.reminderRestore, { id }),
      edit: (id, datos) => call(IpcChannel.reminderEdit, { id, datos }),
      create: (datos) => call(IpcChannel.reminderCreate, { datos })
    },
    materias: {
      list: () => call(IpcChannel.materiasList),
      get: (id) => call(IpcChannel.materiasGet, { id }),
      follow: (id, seguida) => call(IpcChannel.materiasFollow, { id, seguida }),
      onChange: (listener) => subscribe(IpcChannel.materiasChanged, () => listener())
    },
    material: {
      get: (comisionId) => call(IpcChannel.materialGet, { comisionId }),
      search: (busqueda) => call(IpcChannel.materialSearch, { busqueda }),
      progress: () => call(IpcChannel.materialProgress),
      open: (comisionId, id) => call(IpcChannel.materialOpen, { comisionId, id }),
      openOutside: (comisionId, id) => call(IpcChannel.materialOpenOutside, { comisionId, id }),
      showInFolder: (comisionId, id) => call(IpcChannel.materialShowInFolder, { comisionId, id }),
      showFolder: (comisionId) => call(IpcChannel.materialShowFolder, { comisionId }),
      downloadNow: (comisionId, id) => call(IpcChannel.materialDownloadNow, { comisionId, id }),
      onChange: (listener) => subscribe(IpcChannel.materialChanged, () => listener())
    },
    calendar: {
      getState: () => call(IpcChannel.calendarGetState),
      connect: () => call(IpcChannel.calendarConnect),
      cancel: () => call(IpcChannel.calendarCancel),
      disconnect: () => call(IpcChannel.calendarDisconnect),
      dismiss: () => call(IpcChannel.calendarDismiss),
      openGoogle: () => call(IpcChannel.calendarOpenGoogle),
      onChange: (listener) => subscribe(IpcChannel.calendarChanged, listener)
    },
    entregas: {
      form: (comisionId, practicaId) => call(IpcChannel.entregasForm, { comisionId, practicaId }),
      // En Tauri la ventana no ve rutas: el archivo va entero como cuerpo del comando. El pedido, el nombre y la
      // confirmación van como cabeceras, que solo aceptan ASCII.
      send: async (pedido, archivo, envio) => {
        const datos = new Uint8Array(await archivo.arrayBuffer())
        const headers = {
          pedido: encodeURIComponent(JSON.stringify(pedido)),
          archivo: encodeURIComponent(archivo.name),
          envio: encodeURIComponent(JSON.stringify(envio))
        }
        return bridge.invoke(tauriCommand(IpcChannel.entregasSend), datos, { headers })
      },
      countdown: (on) => call(IpcChannel.entregasCountdown, { on }),
      getSimulation: () => call(IpcChannel.entregasGetSimulation),
      setSimulation: (on) => call(IpcChannel.entregasSetSimulation, { on }),
      onWindowAway: (listener) => subscribe(IpcChannel.entregasWindowAway, () => listener())
    },
    mensajes: {
      teachers: (comisionId) => call(IpcChannel.mensajesTeachers, { comisionId }),
      reply: (pedido, token) => call(IpcChannel.mensajesReply, { pedido, token }),
      compose: (pedido, token) => call(IpcChannel.mensajesCompose, { pedido, token })
    },
    theme: {
      set: (theme) => call(IpcChannel.themeSet, { theme })
    },
    updates: {
      getState: () => call(IpcChannel.updatesGetState),
      check: () => call(IpcChannel.updatesCheck),
      install: () => call(IpcChannel.updatesInstall),
      onChange: (listener) => subscribe(IpcChannel.updatesChanged, listener)
    },
    miel: {
      open: (path) => call(IpcChannel.mielOpen, { path })
    },
    notifications: {
      list: () => call(IpcChannel.notificationsList),
      unread: () => call(IpcChannel.notificationsUnread),
      markAllRead: () => call(IpcChannel.notificationsMarkAllRead),
      onChange: (listener) => subscribe(IpcChannel.notificationsChanged, () => listener()),
      onToast: (listener) => subscribe(IpcChannel.notificationsToast, listener),
      onNavigate: (listener) => subscribe(IpcChannel.appNavigate, listener)
    }
  }
}
