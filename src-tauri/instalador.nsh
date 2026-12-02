; El asistente de Colmena (Rust), como el de Electron (build/installer.nsh): licencia, carpeta, carpeta del menú Inicio,
; tareas adicionales y un resumen antes de instalar. Las actualizaciones instalan en modo pasivo: se saltean las
; pantallas y respetan lo que se eligió la primera vez.
;
; La plantilla de Tauri no tiene dónde sumar pantallas. Como incluye este archivo antes de declarar las suyas, se
; redefinen las macros de MUI de las dos últimas: la de instalación va con las pantallas propias adelante, y la final,
; sin la casilla del acceso directo, que ya está en las tareas.

!define COLMENA_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define COLMENA_APROBADO_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
; El identificador, que la plantilla define más abajo: la del modo real tiene otro, y así no se pisan.
!define COLMENA_RUN_NAME "${BUNDLEID}"
; El argumento con que la app abre junto al reloj (OCULTA, en main.rs).
!define COLMENA_ARG_OCULTA "--oculta"

; La licencia con "Acepto" y "No acepto": hasta aceptar no se puede seguir.
!define MUI_LICENSEPAGE_RADIOBUTTONS

; Antes de la primera pantalla: después, la reinstalación puede haber desinstalado la que estaba.
!define MUI_CUSTOMFUNCTION_GUIINIT colmenaAlEmpezar

!macroundef MUI_PAGE_INSTFILES
!macro MUI_PAGE_INSTFILES
  Var tareaEscritorio
  Var tareaInicio
  Var casillaEscritorio
  Var casillaInicio

  Page custom paginaTareasCrear paginaTareasSalir
  Page custom paginaListoCrear paginaListoSalir
  !insertmacro MUI_PAGE_INIT
  !insertmacro MUI_PAGEDECLARATION_INSTFILES

  ; Si ya estaba instalada, las pantallas proponen lo que tiene ahora.
  Function colmenaAlEmpezar
    StrCpy $tareaEscritorio "1"
    StrCpy $tareaInicio "1"
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "InstallLocation"
    ${If} $0 != ""
      ReadRegStr $0 HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}"
      ${If} $0 == ""
        StrCpy $tareaInicio "0"
      ${EndIf}
      ${IfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
        StrCpy $tareaEscritorio "0"
      ${EndIf}
    ${EndIf}
  FunctionEnd

  Function paginaTareasCrear
    ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
    !insertmacro MUI_HEADER_TEXT "Tareas adicionales" "¿Qué más querés que haga el instalador?"
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 12u "Marcá las tareas que quieras y tocá Siguiente."
    Pop $0
    ${NSD_CreateCheckbox} 0 20u 100% 12u "Crear un acceso directo en el escritorio"
    Pop $casillaEscritorio
    ${If} $tareaEscritorio == "1"
      ${NSD_Check} $casillaEscritorio
    ${EndIf}
    ${NSD_CreateCheckbox} 0 36u 100% 12u "Iniciar Colmena con Windows (queda junto al reloj, sin abrir la ventana)"
    Pop $casillaInicio
    ${If} $tareaInicio == "1"
      ${NSD_Check} $casillaInicio
    ${EndIf}
    nsDialogs::Show
  FunctionEnd

  Function paginaTareasSalir
    ${NSD_GetState} $casillaEscritorio $tareaEscritorio
    ${NSD_GetState} $casillaInicio $tareaInicio
  FunctionEnd

  Function paginaListoCrear
    ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
    !insertmacro MUI_HEADER_TEXT "Listo para instalar" "Colmena está lista para instalarse en esta PC."
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 20u "Revisá lo que elegiste. Tocá Instalar para seguir, o Atrás para cambiar algo."
    Pop $0
    StrCpy $1 "Carpeta de instalación:$\r$\n      $INSTDIR"
    ${If} $tareaEscritorio == "1"
    ${OrIf} $tareaInicio == "1"
      StrCpy $1 "$1$\r$\n$\r$\nTareas adicionales:"
      ${If} $tareaEscritorio == "1"
        StrCpy $1 "$1$\r$\n      Crear un acceso directo en el escritorio"
      ${EndIf}
      ${If} $tareaInicio == "1"
        StrCpy $1 "$1$\r$\n      Iniciar Colmena con Windows"
      ${EndIf}
    ${EndIf}
    nsDialogs::CreateControl EDIT ${DEFAULT_STYLES}|${WS_TABSTOP}|${WS_VSCROLL}|${ES_MULTILINE}|${ES_READONLY} ${WS_EX_CLIENTEDGE} 0 24u 100% 100u "$1"
    Pop $0
    nsDialogs::Show
  FunctionEnd

  ; Sin permiso para escribir en la carpeta (por ejemplo, Archivos de programa) la instalación fallaría a la mitad: se
  ; avisa acá, antes de empezar.
  Function paginaListoSalir
    ; Se prueba en la primera carpeta que ya existe: así no se crea ninguna antes de instalar.
    StrCpy $2 $INSTDIR
    ${DoUntil} ${FileExists} "$2\*.*"
      ${GetParent} $2 $2
      ${If} $2 == ""
        ${ExitDo}
      ${EndIf}
    ${Loop}
    ClearErrors
    FileOpen $1 "$2\colmena-prueba.tmp" w
    ${If} ${Errors}
      StrCpy $3 "0"
    ${Else}
      FileClose $1
      Delete "$2\colmena-prueba.tmp"
      StrCpy $3 "1"
    ${EndIf}
    ${If} $3 != "1"
      MessageBox MB_ICONEXCLAMATION|MB_OK "No se puede instalar en $INSTDIR porque tu usuario no tiene permiso para escribir ahí. Tocá Atrás y elegí otra carpeta."
      Abort
    ${EndIf}
  FunctionEnd
!macroend

!macroundef MUI_PAGE_FINISH
!macro MUI_PAGE_FINISH
  !undef MUI_FINISHPAGE_SHOWREADME
  !undef MUI_FINISHPAGE_SHOWREADME_TEXT
  !undef MUI_FINISHPAGE_SHOWREADME_FUNCTION
  !insertmacro MUI_PAGE_INIT
  !insertmacro MUI_PAGEDECLARATION_FINISH
!macroend

; Con las pantallas, lo que se eligió. En silencio (/S), lo que pide quien instala: /INICIO para iniciar con Windows y
; /NOESCRITORIO para no dejar el acceso en el escritorio. Una actualización respeta lo que había.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
    ${If} $tareaEscritorio == "1"
      Call CreateOrUpdateDesktopShortcut
    ${Else}
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
    ; Marcar "Iniciar Colmena con Windows" la activa aunque estuviera desactivada en el Administrador de tareas.
    DeleteRegValue HKCU "${COLMENA_APROBADO_KEY}" "${COLMENA_RUN_NAME}"
    ${If} $tareaInicio == "1"
      WriteRegStr HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" ${COLMENA_ARG_OCULTA}'
    ${Else}
      DeleteRegValue HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}"
    ${EndIf}
  ${ElseIf} ${Silent}
  ${AndIf} $UpdateMode <> 1
    ClearErrors
    ${GetOptions} $CMDLINE "/INICIO" $0
    ${IfNot} ${Errors}
      WriteRegStr HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" ${COLMENA_ARG_OCULTA}'
    ${EndIf}
    ClearErrors
    ${GetOptions} $CMDLINE "/NOESCRITORIO" $0
    ${IfNot} ${Errors}
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
!macroend

; Al desinstalar deja de arrancar con Windows; en una actualización, la entrada queda.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "${COLMENA_RUN_KEY}" "${COLMENA_RUN_NAME}"
    DeleteRegValue HKCU "${COLMENA_APROBADO_KEY}" "${COLMENA_RUN_NAME}"
  ${EndIf}
!macroend
