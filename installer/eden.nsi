; Eden's installer, for the current user only, so Windows asks for no permission.
; Build it with installer/build.mjs.
Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include Sections.nsh

!define ID "app.eden.assistant" ; the same as in app/src/startup.rs
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Eden"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"

Name "Eden"
OutFile "${OUT}"
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS Win10
BrandingText "Eden ${VERSION}"
InstallDir "$LOCALAPPDATA\Programs\Eden"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"
SetCompressor lzma
SetCompressorDictSize 32
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Eden"
VIAddVersionKey FileDescription "Eden Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""

!define MUI_ICON "${REPO}\app\icons\icon.ico"
!define MUI_UNICON "${REPO}\app\icons\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDE}"
!define MUI_WELCOMEPAGE_TITLE "Install Eden ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Eden is a voice assistant that waits for “Hey Eden”.$\r$\n$\r$\nChats, settings and speech models are kept in the folder EdenData in your user folder. If Eden is running, Setup closes it."
!insertmacro MUI_PAGE_WELCOME
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_PAGE_HEADER_TEXT "Choose what you want"
!define MUI_PAGE_HEADER_SUBTEXT "You can change this later."
!define MUI_COMPONENTSPAGE_TEXT_TOP "Tick what Setup should do."
!define MUI_COMPONENTSPAGE_TEXT_COMPLIST " "
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipForUpdate
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckFolder
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Eden is installed"
!define MUI_FINISHPAGE_TEXT "The first start shows you how to add a free key and test your microphone.$\r$\n$\r$\nUninstall Eden at any time from Windows Settings, under Apps."
!define MUI_FINISHPAGE_RUN "$INSTDIR\eden.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "--open"
!define MUI_FINISHPAGE_RUN_TEXT "Start Eden"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Var Data
Var Installed ; not empty for an update

; Like data_dir() in app/src/settings.rs.
!macro FindData
  ReadEnvStr $Data EDEN_DATA
  ${If} $Data == ""
    StrCpy $Data "$PROFILE\EdenData"
  ${EndIf}
!macroend

; Asks the running Eden to end, then deletes the program once it is no longer in use.
!macro CloseEden WITH
  ExecWait '"${WITH}" --quit'
  StrCpy $0 0
  ${DoWhile} ${FileExists} "$INSTDIR\eden.exe"
    ClearErrors
    Delete "$INSTDIR\eden.exe"
    ${If} ${Errors}
      IntOp $0 $0 + 1
      ${If} $0 > 40
        MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "Eden is still running. Quit it from its icon near the clock, then try again." /SD IDCANCEL IDRETRY +2
        Abort "Eden is still running."
        StrCpy $0 0
      ${EndIf}
      Sleep 250
    ${EndIf}
  ${Loop}
!macroend

Section "Eden" Main
  SectionIn RO
  !insertmacro FindData
  SetOutPath $INSTDIR
  ; The new program knows how to close an older one.
  File /oname=eden.new.exe "${PROGRAM}"
  !insertmacro CloseEden "$INSTDIR\eden.new.exe"
  Rename "$INSTDIR\eden.new.exe" "$INSTDIR\eden.exe"
  File "${REPO}\installer\THIRD-PARTY.txt"

  ; Files that are already there are kept.
  SetOverwrite off
  SetOutPath "$Data\models"
  File /r "${DATA}\models\*.*"
  SetOutPath "$Data\noca\${NOCA}"
  File "${DATA}\noca\${NOCA}\computer_controller.exe"
  File "${DATA}\noca\${NOCA}\service-transport.json"
  File "${DATA}\noca\${NOCA}\LICENSE"
  File "${DATA}\noca\${NOCA}\NOTICE"
  File "${DATA}\noca\${NOCA}\THIRD-PARTY.txt"
  SetOutPath "$Data\noca\${NOCA}\third_party"
  File /r "${DATA}\noca\${NOCA}\third_party\*.*"
  SetOverwrite on
  SetOutPath $INSTDIR

  CreateShortcut "$SMPROGRAMS\Eden.lnk" "$INSTDIR\eden.exe" "--open"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Eden"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\eden.exe"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  SectionGetSize ${Main} $0
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0
SectionEnd

Section "Start with Windows" Login
SectionEnd

Section "Desktop shortcut" Desktop
SectionEnd

; On an update, unticking a box also takes away what was there.
Section "-Choices"
  ${If} ${SectionIsSelected} ${Login}
    WriteRegStr HKCU "${RUN}" "Eden" '"$INSTDIR\eden.exe"'
  ${Else}
    DeleteRegValue HKCU "${RUN}" "Eden"
  ${EndIf}
  ${If} ${SectionIsSelected} ${Desktop}
    CreateShortcut "$DESKTOP\Eden.lnk" "$INSTDIR\eden.exe" "--open"
  ${Else}
    Delete "$DESKTOP\Eden.lnk"
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Main} "Eden, its speech models, and NVIDIA's NOCA for working in other apps."
  !insertmacro MUI_DESCRIPTION_TEXT ${Login} "Eden waits for “Hey Eden” from the moment you sign in. You can change this later in the menu of its icon near the clock."
  !insertmacro MUI_DESCRIPTION_TEXT ${Desktop} "Opens Eden's window."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; An update starts with the choices as they are now.
Function .onInit
  ReadRegStr $Installed HKCU "${UNINSTALL}" "UninstallString"
  ${If} $Installed != ""
    ReadRegStr $0 HKCU "${RUN}" "Eden"
    ${If} $0 == ""
      !insertmacro UnselectSection ${Login}
    ${EndIf}
    ${IfNot} ${FileExists} "$DESKTOP\Eden.lnk"
      !insertmacro UnselectSection ${Desktop}
    ${EndIf}
  ${EndIf}
FunctionEnd

Function SkipForUpdate
  ${If} $Installed != ""
    Abort
  ${EndIf}
FunctionEnd

Function CheckFolder
  ClearErrors
  CreateDirectory $INSTDIR
  FileOpen $0 "$INSTDIR\eden.test" w
  ${If} ${Errors}
    MessageBox MB_ICONEXCLAMATION "Eden cannot write to this folder. Please choose another one."
    Abort
  ${EndIf}
  FileClose $0
  Delete "$INSTDIR\eden.test"
FunctionEnd

Section "Uninstall"
  !insertmacro FindData
  !insertmacro CloseEden "$INSTDIR\eden.exe"
  Delete "$INSTDIR\eden.new.exe"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Eden.lnk"
  Delete "$DESKTOP\Eden.lnk"
  DeleteRegValue HKCU "${RUN}" "Eden"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\${ID}"
  DeleteRegKey HKCU "${UNINSTALL}"

  ; "uninstall.exe /S /ERASE" answers yes without asking.
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/ERASE" $2
  IfErrors 0 erase
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete everything Eden saved?$\r$\n$\r$\nThat is your chats, memory, reminders, settings, API keys and the speech models in $Data. This cannot be undone." /SD IDNO IDNO keep
  erase:
  ; Only what is Eden's own: the folder may hold other things.
  Delete "$Data\chats.db*"
  Delete "$Data\memory.db*"
  Delete "$Data\settings.toml"
  Delete "$Data\eden.log"
  Delete "$Data\eden.old.log"
  ; If one of these is a link to another drive, only the link goes.
  RMDir "$Data\models"
  RMDir /r "$Data\models"
  RMDir "$Data\noca"
  RMDir /r "$Data\noca"
  RMDir /r "$Data\cache"
  RMDir "$Data"
  nsExec::Exec 'cmdkey /delete:Eden/groq'
  Pop $0
  nsExec::Exec 'cmdkey /delete:Eden/gemini'
  Pop $0
  nsExec::Exec 'cmdkey /delete:Eden/tavily'
  Pop $0
  RMDir /r "$LOCALAPPDATA\${ID}" ; the window's browser data
  keep:
SectionEnd
