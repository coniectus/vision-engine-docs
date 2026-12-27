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
