; AI apps keep eru.exe running in the background, and Windows can't replace or delete a file
; that is running. Stop only the copy in this install folder; the AI app starts it again.
!macro STOP_ERU
  ; The folder goes through the environment, so a quote in the user's name does no harm.
  System::Call 'kernel32::SetEnvironmentVariable(t "ERU_DIR", t "$INSTDIR")'
  ; Not Get-Process: this installer is 32-bit, and from there it can't see where eru.exe is.
  nsExec::Exec `powershell -NoProfile -NonInteractive -WindowStyle Hidden -Command "Get-CimInstance Win32_Process | Where-Object { $$_.Name -in 'eru.exe', 'eru-app.exe' -and $$_.ExecutablePath -and (Split-Path $$_.ExecutablePath) -eq $$env:ERU_DIR } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force }"`
  Pop $0
  Sleep 500
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro STOP_ERU
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro STOP_ERU
  ; What `login.rs` wrote. An update keeps it.
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "eru"
  ${EndIf}
!macroend
