; Added to the start of the installer that Tauri makes.
!include LogicLib.nsh
!include FileFunc.nsh

; An update keeps the folder, the shortcuts and the terms, so it goes from the first page to the installation.
; The first page below takes this name and clears it.
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE AfterWelcome
Function AfterWelcome
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
    ; Past the license, the question about the old version, the folder and the start menu page, which is always skipped.
    ; It has to land on a page that is shown, or the same jump is made again and the installer ends.
    SendMessage $HWNDPARENT 0x408 5 0
    Abort
  ${EndIf}
FunctionEnd

; Add the install directory to the current user's PATH without truncating long PATH values or expanding %VARS%.
!macro NSIS_HOOK_PREINSTALL
  Delete "$INSTDIR\vw-docs.exe.old"
  ${If} ${FileExists} "$INSTDIR\vw-docs.exe"
    ClearErrors
    Delete "$INSTDIR\vw-docs.exe"
    ${If} ${Errors}
      ; A running MCP client keeps vw-docs.exe mapped; NTFS allows renaming it aside without killing live MCP sessions.
      Rename "$INSTDIR\vw-docs.exe" "$INSTDIR\vw-docs.exe.old"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$INSTDIR\vw-docs.exe.old"
    Delete /REBOOTOK "$INSTDIR\vw-docs.exe.old"
  ${EndIf}
  System::Call 'Kernel32::SetEnvironmentVariable(t "VW_INSTDIR", t "$INSTDIR")'
  nsExec::Exec `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command "$$d=$$env:VW_INSTDIR.TrimEnd([char]92);$$k=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment',$$true);if($$k){$$cur=$$k.GetValue('Path','',[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames);$$p=@($$cur-split ';'|Where-Object{$$_.Trim()});if(-not($$p|Where-Object{$$_.Trim().TrimEnd([char]92)-ieq $$d})){$$k.SetValue('Path',(($$p+$$d)-join ';'),[Microsoft.Win32.RegistryValueKind]::ExpandString)};$$k.Close()}"`
  Pop $0
  System::Call 'User32::SendNotifyMessageW(p 0xFFFF, i 0x001A, p 0, w "Environment")'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete /REBOOTOK "$INSTDIR\vw-docs.exe.old"
  ${If} ${FileExists} "$INSTDIR\vw-docs.exe"
    ClearErrors
    Delete "$INSTDIR\vw-docs.exe"
    ${If} ${Errors}
      Rename "$INSTDIR\vw-docs.exe" "$INSTDIR\vw-docs.exe.old"
      Delete /REBOOTOK "$INSTDIR\vw-docs.exe.old"
    ${EndIf}
  ${EndIf}
!macroend

; Remove the install directory from the current user's PATH on full uninstall (keep during /UPDATE).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    System::Call 'Kernel32::SetEnvironmentVariable(t "VW_INSTDIR", t "$INSTDIR")'
    nsExec::Exec `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command "$$d=$$env:VW_INSTDIR.TrimEnd([char]92);$$k=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment',$$true);if($$k){$$cur=$$k.GetValue('Path','',[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames);$$p=@($$cur-split ';'|Where-Object{$$_.Trim()-and($$_.Trim().TrimEnd([char]92)-ine $$d)});if($$p.Count -gt 0){$$k.SetValue('Path',($$p-join ';'),[Microsoft.Win32.RegistryValueKind]::ExpandString)}else{$$k.DeleteValue('Path',$$false)};$$k.Close()}"`
    Pop $0
    System::Call 'User32::SendNotifyMessageW(p 0xFFFF, i 0x001A, p 0, w "Environment")'
  ${EndIf}
!macroend
