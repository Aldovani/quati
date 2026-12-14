; Ganchos do instalador do Windows (NSIS).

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
