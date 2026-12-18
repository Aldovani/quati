; Ganchos do instalador do Windows (NSIS).

; O executável se chamava idle-deck.exe até a 0.1.3. O instalador do Tauri já
; apaga o antigo e reaponta os atalhos; aqui a entrada de abrir com o sistema
; (valor "Quati" em Run) passa a abrir o quati.exe. O app também regrava a
; entrada ao abrir (src-tauri/src/renomear.rs), mas assim já funciona no
; próximo login mesmo se o app não for aberto antes.
!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
  ${If} $0 != ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
  ${EndIf}
!macroend

; "Apagar os dados do app" ao desinstalar: o Tauri apaga as pastas com o
; identifier (app.idledeck.desktop); os dados ficam em %APPDATA%\Quati
; (ver src-tauri/src/pastas.rs). Numa atualização não apaga nada.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$APPDATA\Quati"
  ${EndIf}
!macroend
