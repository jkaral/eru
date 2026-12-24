; AI apps keep eru.exe running in the background, and Windows can't replace or delete a file
; that is running. Stop only the copy in this install folder; the AI app starts it again.
!macro STOP_ERU
  nsExec::Exec `powershell -NoProfile -NonInteractive -WindowStyle Hidden -Command "Get-Process eru,eru-app -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and (Split-Path $$_.Path) -eq '$INSTDIR' } | Stop-Process -Force"`
  Pop $0
  Sleep 500
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro STOP_ERU
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro STOP_ERU
!macroend
