; Aequalis NSIS installer hooks.
;
; The optional AequalisSvc Windows service runs aequalis-svc.exe from the
; application directory. A running service locks that image, so stop it before
; the installer replaces files and start it again after installation.
;
; The installer is normally elevated for per-machine installs. A per-user
; install that has a system service installed will be asked to run elevated.
; Silent updates abort instead of showing a blocking message box.

Var /GLOBAL AequalisSvcResult
Var /GLOBAL AequalisSvcOutput
Var /GLOBAL AequalisSvcWasRunning
Var /GLOBAL AequalisSvcWait

!macro AequalisSvcAbort Message
  DetailPrint "${Message}"
  IfSilent +2
    MessageBox MB_ICONSTOP|MB_OK "${Message}"
  Abort
!macroend

!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToStack 'sc.exe query AequalisSvc'
  Pop $AequalisSvcResult
  Pop $AequalisSvcOutput
  ${If} $AequalisSvcResult == 0
    nsExec::ExecToStack 'sc.exe stop AequalisSvc'
    Pop $AequalisSvcResult
    Pop $AequalisSvcOutput
    ${If} $AequalisSvcResult == 0
      StrCpy $AequalisSvcWasRunning 1
      StrCpy $AequalisSvcWait 0
      ${Do}
        nsExec::ExecToStack 'cmd.exe /c "sc.exe query AequalisSvc | findstr /C:STOPPED"'
        Pop $AequalisSvcResult
        Pop $AequalisSvcOutput
        ${If} $AequalisSvcResult == 0
          ${ExitDo}
        ${EndIf}
        Sleep 500
        IntOp $AequalisSvcWait $AequalisSvcWait + 1
      ${LoopWhile} $AequalisSvcWait < 30
      ${If} $AequalisSvcWait >= 30
        !insertmacro AequalisSvcAbort "AequalisSvc did not stop within 15 seconds. Stop it manually and retry. / 无法停止 AequalisSvc，请手动停止服务后重试。"
      ${EndIf}
    ${ElseIf} $AequalisSvcResult == 1062
      ; ERROR_SERVICE_NOT_ACTIVE: the service existed but was already stopped.
      StrCpy $AequalisSvcWasRunning 0
    ${Else}
      !insertmacro AequalisSvcAbort "AequalisSvc is running but the installer could not stop it. Run the installer as administrator and retry. / 无法停止 AequalisSvc，请以管理员身份运行安装器后重试。"
    ${EndIf}
  ${EndIf}

  ; The tray-only UI may have spawned a user-level local worker. It also locks
  ; aequalis-svc.exe; stop it so the installer can replace the binary. The UI
  ; relaunches after an update and starts a fresh worker.
  DetailPrint "Stopping user-mode aequalis-svc"
  nsExec::ExecToLog 'taskkill.exe /IM aequalis-svc.exe /F'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Offer a per-entry registry cleanup before files are removed. Interactive
  ; uninstall only; silent uninstall must never block.
  IfSilent AequalisRegistryCleanupSkip
  IfFileExists "$INSTDIR\registry-cleanup.ps1" 0 AequalisRegistryCleanupSkip
  DetailPrint "Opening Aequalis registry cleanup"
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\registry-cleanup.ps1"'
  Pop $0
  AequalisRegistryCleanupSkip:

  ; A system service is optional (FPS/ETW), but an uninstall should not leave
  ; it behind pointing at removed files. Interactive and silent uninstall both
  ; stop and delete it when present.
  nsExec::ExecToStack 'sc.exe query AequalisSvc'
  Pop $AequalisSvcResult
  Pop $AequalisSvcOutput
  ${If} $AequalisSvcResult == 0
    nsExec::ExecToLog 'sc.exe stop AequalisSvc'
    StrCpy $AequalisSvcWait 0
    ${Do}
      nsExec::ExecToStack 'cmd.exe /c "sc.exe query AequalisSvc | findstr /C:STOPPED"'
      Pop $AequalisSvcResult
      Pop $AequalisSvcOutput
      ${If} $AequalisSvcResult == 0
        ${ExitDo}
      ${EndIf}
      Sleep 500
      IntOp $AequalisSvcWait $AequalisSvcWait + 1
    ${LoopWhile} $AequalisSvcWait < 30
    nsExec::ExecToLog 'sc.exe delete AequalisSvc'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $AequalisSvcWasRunning == 1
    DetailPrint "Restarting AequalisSvc"
    nsExec::ExecToLog 'sc.exe start AequalisSvc'
  ${EndIf}
!macroend
