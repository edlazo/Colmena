; Al desinstalar, Colmena deja de arrancar con Windows: la app se anota en Run al abrirse
; (setLoginItemSettings) y NSIS no sabe de esa entrada. Si es una actualización, la app
; nueva se vuelve a anotar sola al abrirse.
!macro customUnInstall
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ar.colmena.notificador"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "ar.colmena.notificador"
!macroend
