import type { AuthState, SitioMiel } from './auth'
import type { BrakeState } from './brake'
import type { CalendarState } from './calendar'
import type { EnvioDeEntrega, FormularioDeEntrega, PedidoDeEntrega, ResultadoDeEntrega } from './entregas'
import type { MateriaDetalle, MateriaResumen } from './materias'
import type { Docente, PedidoDeMensaje, PedidoDeRespuesta, ResultadoDeMensaje } from './mensajes'
import type {
  AperturaDeMaterial,
  BusquedaDeMaterial,
  MaterialDeMateria,
  ProgresoDeMaterial,
  ResultadoDeMaterial
} from './material'
import type { AppNotification, AppSection, Toast } from './notifications'
import type { PanelData } from './panel'
import type { DatosDeRecordatorio, Recordatorio } from './reminders'
import type { SyncState } from './sync'
import type { UpdateState } from './updates'

/** Lo único que la interfaz puede pedirle a la lógica. Se expone como `window.app`. */
export interface AppApi {
  auth: {
    getState(): Promise<AuthState>
    signIn(usuario: string, clave: string, sitio: SitioMiel): Promise<AuthState>
    signOut(): Promise<AuthState>
    /** Reintenta con las credenciales guardadas cuando el estado es `offline`. */
    retry(): Promise<AuthState>
    /** Devuelve la función para dejar de escuchar. */
    onChange(listener: (state: AuthState) => void): () => void
  }
  sync: {
    getState(): Promise<SyncState>
    /** Sincroniza en el momento, a cualquier hora. */
    now(): Promise<SyncState>
    onChange(listener: (state: SyncState) => void): () => void
  }
  brake: {
    getState(): Promise<BrakeState>
    /** "Detener todo": corta las peticiones en curso y no deja salir ninguna más. */
    stop(): Promise<BrakeState>
    /** "Reanudar": vuelve a dejar salir peticiones. */
    resume(): Promise<BrakeState>
    onChange(listener: (state: BrakeState) => void): () => void
  }
  panel: {
    get(): Promise<PanelData>
    /** Avisa que cambiaron los datos (terminó una vuelta, se confirmó algo): hay que volver a pedirlos. */
    onChange(listener: () => void): () => void
  }
  /**
   * Los recordatorios. Las acciones que se usan desde el panel devuelven el panel nuevo; el resto
   * no devuelve nada. Después de cualquiera, el panel avisa que cambiaron los datos.
   */
  reminders: {
    /** Todos, en cualquier estado: primero lo que pide atención. */
    list(): Promise<Recordatorio[]>
    confirm(id: number): Promise<PanelData>
    discard(id: number): Promise<PanelData>
    acceptChange(id: number): Promise<PanelData>
    rejectChange(id: number): Promise<PanelData>
    /** "Lo entregó otro compañero". */
    markDelivered(id: number): Promise<void>
    /** "Volver a activar" uno descartado o dado por entregado por error. */
    restore(id: number): Promise<void>
    edit(id: number, datos: DatosDeRecordatorio): Promise<void>
    create(datos: DatosDeRecordatorio): Promise<void>
  }
  materias: {
    list(): Promise<MateriaResumen[]>
    /** Todo lo que la app guardó de una materia; `null` si ya no está en MIeL. */
    get(id: string): Promise<MateriaDetalle | null>
    /** Sigue o deja de seguir una materia. Devuelve la lista nueva. */
    follow(id: string, seguida: boolean): Promise<MateriaResumen[]>
    /** Avisa que cambiaron los datos (terminó una vuelta): hay que volver a pedirlos. */
    onChange(listener: () => void): () => void
  }
  /** El material de las materias. Un elemento se nombra por su comisión y su número. */
  material: {
    /** `null` si la materia ya no está en MIeL. */
    get(comisionId: string): Promise<MaterialDeMateria | null>
    /** En las materias que se siguen. */
    search(busqueda: BusquedaDeMaterial): Promise<ResultadoDeMaterial[]>
    progress(): Promise<ProgresoDeMaterial>
    /** Lo abre en el visor, con su programa de Windows o en el navegador. Si no estaba bajado, lo baja antes. */
    open(comisionId: string, id: string): Promise<AperturaDeMaterial>
    /** "Abrir con Windows", desde el visor. */
    openOutside(comisionId: string, id: string): Promise<void>
    /** "Mostrar en la carpeta". */
    showInFolder(comisionId: string, id: string): Promise<void>
    /** "Mostrar la carpeta" de una materia, desde el espacio que ocupa cada una. */
    showFolder(comisionId: string): Promise<void>
    /** "Bajar ahora", en un archivo que no se pudo bajar. */
    downloadNow(comisionId: string, id: string): Promise<void>
    /** Avisa que cambiaron los datos (terminó una vuelta, se bajó un archivo): hay que volver a pedirlos. */
    onChange(listener: () => void): () => void
  }
  calendar: {
    getState(): Promise<CalendarState>
    /** Abre el navegador para autorizar a Colmena; termina cuando se autoriza, se cancela o se deja de esperar. */
    connect(): Promise<void>
    /** Deja de esperar la autorización. */
    cancel(): Promise<void>
    /** Borra el calendario "Colmena" de Google y el permiso. */
    disconnect(): Promise<void>
    /** "Ya lo borré": el calendario que quedó en Google se borró a mano. */
    dismiss(): Promise<void>
    /** Abre Google Calendar en el navegador, para borrar a mano el calendario que quedó. */
    openGoogle(): Promise<void>
    onChange(listener: (state: CalendarState) => void): () => void
  }
  entregas: {
    /** Lee de MIeL, en el momento, el formulario de entrega de la práctica; `null` si MIeL no lo muestra. */
    form(comisionId: string, practicaId: string): Promise<FormularioDeEntrega | null>
    /**
     * Al llegar a 0: el proceso principal revisa y manda la entrega, o en modo simulación hace todo
     * menos mandarla. La misma confirmación (`envio.token`) sale una sola vez. Si se rechaza, no se mandó nada.
     */
    send(pedido: PedidoDeEntrega, archivo: File, envio: EnvioDeEntrega): Promise<ResultadoDeEntrega>
    /** Avisa que empezó (o terminó) la cuenta para deshacer: mientras dura no se instala una actualización. */
    countdown(on: boolean): Promise<void>
    /** Si está prendido el modo simulación. */
    getSimulation(): Promise<boolean>
    setSimulation(on: boolean): Promise<boolean>
    /** Avisa que la ventana se escondió junto al reloj o se minimizó: la cuenta para deshacer se cancela. */
    onWindowAway(listener: () => void): () => void
  }
  /** Escribirles a los docentes de una materia que se sigue. Solo en Colmena (Rust). */
  mensajes: {
    /** Lee de MIeL, en el momento, a qué docentes se les puede escribir desde Redactar. */
    teachers(comisionId: string): Promise<Docente[]>
    /**
     * El proceso principal vuelve a abrir el mensaje en MIeL, le responde a quien lo escribió si es docente y lo busca
     * en la bandeja de enviados. La misma confirmación (`token`, un UUID) sale una sola vez, y mientras sale un
     * mensaje no sale otro. Si se rechaza, no salió nada.
     */
    reply(pedido: PedidoDeRespuesta, token: string): Promise<ResultadoDeMensaje>
    /** El proceso principal revisa en Redactar que el destinatario sea docente y manda el mensaje, como `reply`. */
    compose(pedido: PedidoDeMensaje, token: string): Promise<ResultadoDeMensaje>
  }
  /** El modo de la interfaz. Se guarda en esta PC y se aplica al abrir la app. */
  theme: {
    set(theme: Theme): Promise<Theme>
  }
  updates: {
    getState(): Promise<UpdateState>
    /** "Buscar actualizaciones". */
    check(): Promise<UpdateState>
    /** "Actualizar": cierra la app e instala la versión que ya está lista. Devuelve si había una. */
    install(): Promise<boolean>
    onChange(listener: (state: UpdateState) => void): () => void
  }
  miel: {
    /** Abre en el navegador una ruta de MIeL, por ejemplo la de un mensaje. */
    open(path: string): Promise<void>
  }
  notifications: {
    /** El historial, lo más reciente primero. */
    list(): Promise<AppNotification[]>
    unread(): Promise<number>
    /** Marca todo como leído y devuelve el historial. */
    markAllRead(): Promise<AppNotification[]>
    /** Avisa que cambió el historial. */
    onChange(listener: () => void): () => void
    /** Una novedad para mostrar como aviso en la app. */
    onToast(listener: (toast: Toast) => void): () => void
    /** Ir a una pantalla, por ejemplo después de tocar un aviso de Windows. */
    onNavigate(listener: (section: AppSection) => void): () => void
  }
}

/** `system` sigue el modo elegido en Windows. */
export type Theme = 'system' | 'light' | 'dark'

export const isTheme = (value: unknown): value is Theme => value === 'system' || value === 'light' || value === 'dark'

export const IpcChannel = {
  authGetState: 'auth:getState',
  authSignIn: 'auth:signIn',
  authSignOut: 'auth:signOut',
  authRetry: 'auth:retry',
  authChanged: 'auth:changed',
  syncGetState: 'sync:getState',
  syncNow: 'sync:now',
  syncChanged: 'sync:changed',
  brakeGetState: 'brake:getState',
  brakeStop: 'brake:stop',
  brakeResume: 'brake:resume',
  brakeChanged: 'brake:changed',
  panelGet: 'panel:get',
  panelChanged: 'panel:changed',
  reminderConfirm: 'reminder:confirm',
  reminderDiscard: 'reminder:discard',
  reminderAcceptChange: 'reminder:acceptChange',
  reminderRejectChange: 'reminder:rejectChange',
  reminderList: 'reminder:list',
  reminderMarkDelivered: 'reminder:markDelivered',
  reminderRestore: 'reminder:restore',
  reminderEdit: 'reminder:edit',
  reminderCreate: 'reminder:create',
  materiasList: 'materias:list',
  materiasGet: 'materias:get',
  materiasFollow: 'materias:follow',
  materiasChanged: 'materias:changed',
  materialGet: 'material:get',
  materialSearch: 'material:search',
  materialProgress: 'material:progress',
  materialOpen: 'material:open',
  materialOpenOutside: 'material:openOutside',
  materialShowInFolder: 'material:showInFolder',
  materialShowFolder: 'material:showFolder',
  materialDownloadNow: 'material:downloadNow',
  materialChanged: 'material:changed',
  entregasForm: 'entregas:form',
  calendarGetState: 'calendar:getState',
  calendarConnect: 'calendar:connect',
  calendarCancel: 'calendar:cancel',
  calendarDisconnect: 'calendar:disconnect',
  calendarDismiss: 'calendar:dismiss',
  calendarOpenGoogle: 'calendar:openGoogle',
  calendarChanged: 'calendar:changed',
  entregasWindowAway: 'entregas:windowAway',
  entregasSend: 'entregas:send',
  entregasCountdown: 'entregas:countdown',
  entregasGetSimulation: 'entregas:getSimulation',
  entregasSetSimulation: 'entregas:setSimulation',
  mensajesTeachers: 'mensajes:teachers',
  mensajesReply: 'mensajes:reply',
  mensajesCompose: 'mensajes:compose',
  themeSet: 'theme:set',
  updatesGetState: 'updates:getState',
  updatesCheck: 'updates:check',
  updatesInstall: 'updates:install',
  updatesChanged: 'updates:changed',
  mielOpen: 'miel:open',
  notificationsList: 'notifications:list',
  notificationsUnread: 'notifications:unread',
  notificationsMarkAllRead: 'notifications:markAllRead',
  notificationsChanged: 'notifications:changed',
  notificationsToast: 'notifications:toast',
  appNavigate: 'app:navigate'
} as const
