; PageLeaveReinstall runs the old uninstaller *before* NSIS_HOOK_PREINSTALL.
; Check at GUI startup so users can close the running copy without losing work.
!define MUI_CUSTOMFUNCTION_GUIINIT CheckRunningCatalog
!macro DefineCatalogCheck
Function CheckRunningCatalog
  ; The in-app updater skips the NSIS uninstall and exits as setup starts.
  ${If} $UpdateMode = 1
    Return
  ${EndIf}
  IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 done
  retry:
    nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
    Pop $0
    StrCmp $0 0 0 done
    nsis_tauri_utils::StrReplace "$(appRunning)" "{{product_name}}" "${PRODUCTNAME}"
    Pop $0
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$0" IDRETRY retry
    SetErrorLevel 1
    Quit
  done:
FunctionEnd
!macroend

; Do not let a later MSI reuse the removed NSIS installation directory.
; PRODUCTNAME keeps preview and normal installations separate.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\${MANUFACTURER}\${PRODUCTNAME}"
!macroend
