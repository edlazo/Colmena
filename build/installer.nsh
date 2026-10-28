; Asistente de instalación: licencia, carpeta, tareas adicionales y resumen antes de instalar.
; El acceso del menú Inicio va siempre en la carpeta "Colmena" (menuCategory en package.json).
; Las actualizaciones automáticas instalan en silencio (--updated /S): se saltean las pantallas y
; se respeta lo que se eligió la primera vez.

!define COLMENA_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define COLMENA_APROBADO_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
; Mismo nombre y argumento que usaba la app al anotarse sola (src/main/index.ts).
!define COLMENA_RUN_NAME "ar.colmena.notificador"
!define COLMENA_ARG_OCULTA "--oculta"

; Al actualizar, el instalador nuevo y el desinstalador de la versión anterior se fijan si Colmena
; sigue abierta. De fábrica lo hacen con PowerShell, que tarda más de un segundo cada vez que se
; abre, varias veces por actualización; con tasklist (lo que usa electron-builder cuando no hay
; PowerShell) cada vez tarda 0,1 s. Al definir esta macro, electron-builder ya no incluye
; getProcessInfo.nsh ni declara $pid, que la revisión necesita.
!include "getProcessInfo.nsh"
Var pid

!macro customCheckAppRunning
  Var /GLOBAL IsPowerShellAvailable
  StrCpy $IsPowerShellAvailable 1
  !insertmacro _CHECK_APP_RUNNING
!macroend

!ifndef BUILD_UNINSTALLER
  ; La licencia con "Acepto" y "No acepto": hasta aceptar no se puede seguir.
  !define MUI_LICENSEPAGE_RADIOBUTTONS
!endif

; Siempre para el usuario actual, sin la pantalla "¿Para quién se instala?": los datos de la app
; viven en la cuenta de cada persona.
!macro customInstallMode
  StrCpy $isForceCurrentInstall "1"
!macroend

!macro customPageAfterChangeDir
  Var tareaEscritorio
  Var tareaInicio
  Var inicioPrevio
  Var aprobadoPrevio
  Var aprobadoLargo
  Var casillaEscritorio
  Var casillaInicio

  ; Páginas de nsDialogs y no de MUI: la página de carpeta deja pendiente un PRE para la de
  ; instalación (instFilesPre) que una página de MUI insertada acá se quedaría.
  Page custom paginaTareasCrear paginaTareasSalir
  Page custom paginaListoCrear paginaListoSalir

  Function paginaTareasCrear
    ${if} ${isUpdated}
      Abort
    ${endIf}
    !insertmacro MUI_HEADER_TEXT "Tareas adicionales" "¿Qué más querés que haga el instalador?"
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 12u "Marcá las tareas que quieras y tocá Siguiente."
    Pop $0
    ${NSD_CreateCheckbox} 0 20u 100% 12u "Crear un acceso directo en el escritorio"
    Pop $casillaEscritorio
    ${if} $tareaEscritorio == "1"
      ${NSD_Check} $casillaEscritorio
    ${endIf}
    ${NSD_CreateCheckbox} 0 36u 100% 12u "Iniciar Colmena con Windows (queda junto al reloj, sin abrir la ventana)"
    Pop $casillaInicio
    ${if} $tareaInicio == "1"
      ${NSD_Check} $casillaInicio
    ${endIf}
    nsDialogs::Show
  FunctionEnd

  Function paginaTareasSalir
    ${NSD_GetState} $casillaEscritorio $0
    ${if} $0 == ${BST_CHECKED}
      StrCpy $tareaEscritorio "1"
    ${else}
      StrCpy $tareaEscritorio "0"
    ${endIf}
    ${NSD_GetState} $casillaInicio $0
    ${if} $0 == ${BST_CHECKED}
      StrCpy $tareaInicio "1"
    ${else}
      StrCpy $tareaInicio "0"
    ${endIf}
  FunctionEnd

  ; La carpeta final, como la deja instFilesPre: con la subcarpeta de la app si no la tiene.
  Function carpetaFinal
    ${StrContains} $0 "${APP_FILENAME}" $INSTDIR
    ${if} $0 == ""
      StrCpy $0 "$INSTDIR\${APP_FILENAME}"
    ${else}
      StrCpy $0 $INSTDIR
    ${endIf}
  FunctionEnd

  Function paginaListoCrear
    ${if} ${isUpdated}
      Abort
    ${endIf}
    !insertmacro MUI_HEADER_TEXT "Listo para instalar" "Colmena está lista para instalarse en esta PC."
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 20u "Revisá lo que elegiste. Tocá Instalar para seguir, o Atrás para cambiar algo."
    Pop $0
    Call carpetaFinal
    StrCpy $1 "Carpeta de instalación:$\r$\n      $0"
    ${if} $tareaEscritorio == "1"
    ${orIf} $tareaInicio == "1"
      StrCpy $1 "$1$\r$\n$\r$\nTareas adicionales:"
      ${if} $tareaEscritorio == "1"
        StrCpy $1 "$1$\r$\n      Crear un acceso directo en el escritorio"
      ${endIf}
      ${if} $tareaInicio == "1"
        StrCpy $1 "$1$\r$\n      Iniciar Colmena con Windows"
      ${endIf}
    ${endIf}
    nsDialogs::CreateControl EDIT ${DEFAULT_STYLES}|${WS_TABSTOP}|${WS_VSCROLL}|${ES_MULTILINE}|${ES_READONLY} ${WS_EX_CLIENTEDGE} 0 24u 100% 100u "$1"
    Pop $0
    nsDialogs::Show
  FunctionEnd

  ; Sin permiso para escribir en la carpeta (por ejemplo, Archivos de programa) la instalación
  ; fallaría a la mitad: se avisa acá, antes de empezar.
  Function paginaListoSalir
    Call carpetaFinal
    StrCpy $2 "0"
    ${ifNot} ${FileExists} "$0\*.*"
      StrCpy $2 "1"
      ClearErrors
      CreateDirectory "$0"
    ${endIf}
    ClearErrors
    FileOpen $1 "$0\colmena-prueba.tmp" w
    ${if} ${Errors}
      StrCpy $3 "0"
    ${else}
      FileClose $1
      Delete "$0\colmena-prueba.tmp"
      StrCpy $3 "1"
    ${endIf}
    ${if} $2 == "1"
      RMDir "$0"
    ${endIf}
    ${if} $3 != "1"
      MessageBox MB_ICONEXCLAMATION|MB_OK "No se puede instalar en $0 porque tu usuario no tiene permiso para escribir ahí. Tocá Atrás y elegí otra carpeta."
      Abort
    ${endIf}
  FunctionEnd
!macroend

!macro customInit
  StrCpy $tareaEscritorio "1"
  StrCpy $tareaInicio "1"
  ; Si ya estaba instalada, las pantallas proponen lo que tiene ahora.
  ReadRegStr $inicioPrevio HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}"
  ; Si se desactivó en el Administrador de tareas (StartupApproved, binario): el desinstalador de
  ; 0.2.2 y anteriores lo borra también al actualizar, así que se guarda antes y se repone después.
  System::Alloc 64
  Pop $aprobadoPrevio
  System::Call 'advapi32::RegGetValueW(p 0x80000001, w "${COLMENA_APROBADO_KEY}", w "${COLMENA_RUN_NAME}", i 0x08, p 0, p $aprobadoPrevio, *i 64 r1) i .r0'
  ${if} $0 == 0
    StrCpy $aprobadoLargo $1
  ${endIf}
  ReadRegStr $0 SHCTX "${INSTALL_REGISTRY_KEY}" InstallLocation
  ${if} $0 != ""
    ${if} $inicioPrevio == ""
      StrCpy $tareaInicio "0"
    ${endIf}
    ${ifNot} ${FileExists} "$DESKTOP\${SHORTCUT_NAME}.lnk"
      StrCpy $tareaEscritorio "0"
    ${endIf}
  ${endIf}
!macroend

!macro customInstall
  ${ifNot} ${isUpdated}
    ${if} $tareaEscritorio == "0"
      WinShell::UninstShortcut "$newDesktopLink"
      Delete "$newDesktopLink"
    ${endIf}
  ${endIf}

  ; Arrancar con Windows lo decide el instalador, no la app. En una actualización se respeta lo
  ; que había: el desinstalador de las versiones de antes borra la entrada y hay que reponerla.
  ${if} ${isUpdated}
    StrCpy $0 $inicioPrevio
  ${else}
    StrCpy $0 $tareaInicio
    ${if} $0 == "0"
      StrCpy $0 ""
    ${endIf}
  ${endIf}
  ${if} $0 != ""
    WriteRegStr HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}" '"$appExe" ${COLMENA_ARG_OCULTA}'
    ${if} ${isUpdated}
      ${if} $aprobadoLargo != ""
        System::Call 'advapi32::RegSetKeyValueW(p 0x80000001, w "${COLMENA_APROBADO_KEY}", w "${COLMENA_RUN_NAME}", i 3, p $aprobadoPrevio, i $aprobadoLargo)'
      ${endIf}
    ${else}
      ; Marcar "Iniciar Colmena con Windows" lo activa aunque estuviera desactivado en el
      ; Administrador de tareas.
      DeleteRegValue HKCU "${COLMENA_APROBADO_KEY}" "${COLMENA_RUN_NAME}"
    ${endIf}
  ${else}
    DeleteRegValue HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}"
    DeleteRegValue HKCU "${COLMENA_APROBADO_KEY}" "${COLMENA_RUN_NAME}"
  ${endIf}

  ; Una actualización reemplaza Colmena.exe y no toca el acceso directo del escritorio: si el
  ; Explorador miró el ícono justo cuando faltaba el .exe, queda en blanco. Se le pide releerlos
  ; (SHCNE_ASSOCCHANGED, con SHCNF_FLUSH para esperar a que lo haga).
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
!macroend

; Al desinstalar, Colmena deja de arrancar con Windows. En una actualización la entrada queda:
; así se conserva también si la persona la desactivó en el Administrador de tareas.
!macro customUnInstall
  ${ifNot} ${isUpdated}
    DeleteRegValue HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}"
    DeleteRegValue HKCU "${COLMENA_APROBADO_KEY}" "${COLMENA_RUN_NAME}"
  ${endIf}
!macroend
