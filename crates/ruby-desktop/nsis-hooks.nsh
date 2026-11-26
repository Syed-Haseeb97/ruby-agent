; Custom NSIS Installer & Uninstaller Hooks for Ruby Assistant (Tauri 2)
; Configured for Per-User Installation without Admin Escalation

!macro NSIS_HOOK_PREINSTALL
  ; Per-user pre-install hook
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Per-user post-install hook (shortcuts & launch handled by Tauri NSIS template)
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Remove Windows autostart Run entries from CurrentUser registry
  DetailPrint "Removing Ruby autostart entry from CurrentUser Run key..."
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Ruby"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "RubyAssistant"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Skip data-delete prompt completely during update/upgrade mode
  ${If} $UpdateMode <> 1
    ; Prompt before deleting %LOCALAPPDATA%\Ruby; defaults to NO (MB_DEFBUTTON2). Never delete silently.
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Do you want to permanently delete your Ruby memory database, settings, and logs in $LOCALAPPDATA\Ruby? (Windows Credential Manager keys are kept.)" IDYES delete_user_data
      Goto skip_user_data_cleanup
    delete_user_data:
      DetailPrint "Deleting Ruby application data directory: $LOCALAPPDATA\Ruby..."
      RMDir /r "$LOCALAPPDATA\Ruby"
    skip_user_data_cleanup:
  ${EndIf}
!macroend
