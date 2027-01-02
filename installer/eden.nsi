; Eden's installer, for the current user only, so Windows asks for no permission.
; Build it with installer/build.mjs.
Unicode true
!include nsDialogs.nsh
!include WinMessages.nsh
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

Icon "${REPO}\app\icons\icon.ico"
UninstallIcon "${REPO}\app\icons\icon.ico"
Caption "Eden Setup"
UninstallCaption "Eden Setup"
!macro NoSubCaptions
  SubCaption 0 " "
  SubCaption 1 " "
  SubCaption 2 " "
  SubCaption 3 " "
  SubCaption 4 " "
  UninstallSubCaption 0 " "
  UninstallSubCaption 1 " "
  UninstallSubCaption 2 " "
!macroend
!insertmacro NoSubCaptions
XPStyle on
BrandingText " "
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true

!include "${ART}\sizes.nsh"
!include "${REPO}\installer\look.nsh"

Page custom Hello
Page custom Choices ChoicesDone
Page instfiles "" Progress
Page custom Installed InstalledDone
UninstPage custom un.Hello
UninstPage instfiles "" un.Progress
UninstPage custom un.Gone

Var Data
Var Installed ; not empty for an update
Var LoginSwitch
Var LoginLabel
Var DesktopSwitch
Var DesktopLabel
Var Folder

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
        ${If} ${Cmd} `MessageBox MB_ICONEXCLAMATION|MB_RETRYCANCEL "Eden is still running. Quit it from its icon near the clock, then try again." /SD IDCANCEL IDCANCEL`
          !insertmacro Fail "Eden is still running, so I stopped. Quit it, then start this again."
        ${EndIf}
        StrCpy $0 0
      ${EndIf}
      Sleep 250
    ${EndIf}
  ${Loop}
!macroend

Section "Eden" Main
  SectionIn RO
  !insertmacro FindData
  SetDetailsPrint textonly
  DetailPrint "Copying Eden."
  SetDetailsPrint listonly
!ifdef PREVIEW
  ; Shows the pages and installs nothing, but writes an uninstaller that only
  ; shows its pages too.
  Sleep 1500
  WriteUninstaller "$EXEDIR\Eden-Uninstall-Preview.exe"
!else
  SetOutPath $INSTDIR
  ; The new program knows how to close an older one.
  File /oname=eden.new.exe "${PROGRAM}"
  !insertmacro CloseEden "$INSTDIR\eden.new.exe"
  Rename "$INSTDIR\eden.new.exe" "$INSTDIR\eden.exe"
  File "${REPO}\installer\THIRD-PARTY.txt"
  File "/oname=LICENSE.txt" "${REPO}\LICENSE"

  SetDetailsPrint textonly
  DetailPrint "Copying my hearing and my voice. This takes a few minutes."
  SetDetailsPrint listonly
  ; Files that are already there are kept.
  SetOverwrite off
  ; The speech models of earlier versions.
  RMDir /r "$Data\models\kokoro-int8-en-v0_19"
  RMDir /r "$Data\models\sherpa-onnx-moonshine-base-en-quantized-2026-02-27"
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
!endif
SectionEnd

Section "Start with Windows" Login
SectionEnd

Section "Desktop shortcut" Desktop
SectionEnd

; On an update, unticking a box also takes away what was there.
Section "-Choices"
!ifndef PREVIEW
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
!endif
SectionEnd

!insertmacro Look "."

Function Hello
  !insertmacro Page 1
  !insertmacro Say $0 $Title ${LIGHT} ${PAD} 52 390 60 "Hi, I’m Eden."
  !insertmacro Say $0 $Text ${LIGHT} ${PAD} 112 368 100 "I’m a voice assistant. I wait for “Hey Eden”, then I answer, look things up and do small jobs on your computer."
  !insertmacro Say $0 $Text ${SUN} ${PAD} 212 368 100 "Your chats, settings and my speech models stay in the folder EdenData in your user folder. If I’m running already, Setup closes me."
  !insertmacro NoButton 3
  !insertmacro Button 1 continue "Continue" 532
  !insertmacro Button 2 cancel "Cancel" 414
  nsDialogs::Show
FunctionEnd

; A switch that is on or off, with a line of text to its right. Both can be clicked.
!macro Switch BUTTON LABEL CLICKED Y TEXT
  ${NSD_CreateButton} 0 0 10 10 "${TEXT}"
  Pop ${BUTTON}
  !insertmacro Place ${BUTTON} ${PAD} ${Y} 52 32
  ${NSD_OnClick} ${BUTTON} ${CLICKED}
  IntOp $8 ${Y} + 2
  !insertmacro Say ${LABEL} $Strong ${LIGHT} 104 $8 300 26 "${TEXT}"
  ${NSD_OnClick} ${LABEL} ${CLICKED}
!macroend

!macro Turn SECTION BUTTON TEXT
  ${If} ${SectionIsSelected} ${SECTION}
    !insertmacro Face ${BUTTON} on
    SendMessage ${BUTTON} ${WM_SETTEXT} 0 "STR:${TEXT}, on"
  ${Else}
    !insertmacro Face ${BUTTON} off
    SendMessage ${BUTTON} ${WM_SETTEXT} 0 "STR:${TEXT}, off"
  ${EndIf}
!macroend

!macro Flip SECTION
  Pop $0
  ${If} ${SectionIsSelected} ${SECTION}
    !insertmacro UnselectSection ${SECTION}
  ${Else}
    !insertmacro SelectSection ${SECTION}
  ${EndIf}
!macroend

Function ShowSwitches
  !insertmacro Turn ${Login} $LoginSwitch "Start with Windows"
  !insertmacro Turn ${Desktop} $DesktopSwitch "Desktop shortcut"
FunctionEnd

Function FlipLogin
  !insertmacro Flip ${Login}
  Call ShowSwitches
FunctionEnd

Function FlipDesktop
  !insertmacro Flip ${Desktop}
  Call ShowSwitches
FunctionEnd

Function Choices
  !insertmacro Page 2
  !insertmacro Say $0 $Title ${LIGHT} ${PAD} 52 390 60 "What do you want?"
  !insertmacro Switch $LoginSwitch $LoginLabel FlipLogin 118 "Start with Windows"
  !insertmacro Say $0 $Text ${LIGHT} 104 146 300 26 "I listen as soon as you sign in."
  !insertmacro Switch $DesktopSwitch $DesktopLabel FlipDesktop 188 "Desktop shortcut"
  Call ShowSwitches
  ; An update stays where it is.
  ${If} $Installed == ""
    !insertmacro Say $0 $Text ${SUN} ${PAD} 244 300 26 "Folder"
    ${Px} $1 48
    ${Px} $2 283
    ${Px} $3 220
    ${Px} $4 24
    nsDialogs::CreateControl EDIT 0x50010080 0 $1 $2 $3 $4 "$INSTDIR"
    Pop $Folder
    SendMessage $Folder ${WM_SETFONT} $Text 0
    SetCtlColors $Folder ${LIGHT} ${CHARCOAL}
    ; The field has no frame of its own and lies on a charcoal ground. What is
    ; made first is on top.
    !insertmacro Say $0 $Text ${LIGHT} ${PAD} 274 244 44 ""
    SetCtlColors $0 ${LIGHT} ${CHARCOAL}
    System::Call 'gdi32::CreateRoundRectRgn(i 0, i 0, i r3, i r4, i r4, i r4) p .r5'
    System::Call 'user32::SetWindowRgn(p r0, p r5, i 1)'
    ${NSD_CreateButton} 0 0 10 10 "Change the folder"
    Pop $0
    ${NSD_OnClick} $0 ChangeFolder
    StrCpy $9 $0
    !insertmacro Face $9 change
    !insertmacro Place $9 292 274 ${WIDTH_change} 44
    !insertmacro Button 1 install "Install" 546
  ${Else}
    !insertmacro Button 1 update "Update" 546
  ${EndIf}
  !insertmacro NoButton 2
  !insertmacro Button 3 back "Back" 440
  nsDialogs::Show
FunctionEnd

Function ChangeFolder
  Pop $0
  nsDialogs::SelectFolderDialog "Where should Eden be installed?" "$INSTDIR"
  Pop $0
  ${If} $0 != error
    ; Its own folder, so that nothing else is touched when it is removed.
    ${GetFileName} $0 $1
    ${If} $1 != "Eden"
      StrCpy $1 $0 1 -1
      ${If} $1 != "\"
        StrCpy $0 "$0\"
      ${EndIf}
      StrCpy $0 "$0Eden"
    ${EndIf}
    ${NSD_SetText} $Folder $0
  ${EndIf}
FunctionEnd

Function ChoicesDone
  ${If} $Installed == ""
    ${NSD_GetText} $Folder $0
    StrCpy $INSTDIR $0
    Call CheckFolder
    Call CheckSpace
  ${EndIf}
FunctionEnd

Function Progress
  !insertmacro ProgressPage 3 "Getting ready."
FunctionEnd

Function Installed
  !insertmacro Page 4
  !insertmacro Say $0 $Title ${LIGHT} ${PAD} 52 390 60 "I’m here."
  !insertmacro Say $0 $Text ${LIGHT} ${PAD} 112 368 80 "Eden is installed. The first start shows you how to add a free key and test your microphone."
  !insertmacro Say $0 $Text ${SUN} ${PAD} 192 368 80 "You can uninstall Eden at any time in Windows Settings, under Apps."
  !insertmacro NoButton 3
  !insertmacro Button 1 start "Start Eden" 518
  !insertmacro Button 2 close "Close" 408
  nsDialogs::Show
FunctionEnd

Function InstalledDone
!ifndef PREVIEW
  Exec '"$INSTDIR\eden.exe" --open'
!endif
FunctionEnd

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

; Nearly all of it goes into EdenData.
Function CheckSpace
  !insertmacro FindData
  SectionGetSize ${Main} $0
  IntOp $0 $0 / 1024
  ${GetRoot} "$Data" $1
  ${DriveSpace} "$1\" "/D=F /S=M" $2
  ${If} $2 < $0
    MessageBox MB_ICONEXCLAMATION "Eden needs $0 MB on drive $1, and only $2 MB are free. Make some room, then try again."
    Abort
  ${EndIf}
FunctionEnd

!insertmacro Look "un."

Function un.Hello
  !insertmacro Page 4
  !insertmacro Say $0 $Title ${LIGHT} ${PAD} 52 390 60 "Uninstall Eden?"
  !insertmacro Say $0 $Text ${LIGHT} ${PAD} 112 368 100 "This removes the program. Next, Setup asks whether to delete your chats, memory, settings and keys as well."
  !insertmacro NoButton 3
  !insertmacro Button 1 uninstall "Uninstall" 530
  !insertmacro Button 2 cancel "Cancel" 412
  nsDialogs::Show
FunctionEnd

Function un.Progress
  !insertmacro ProgressPage 2 "Tidying up."
FunctionEnd

Function un.Gone
  !insertmacro Page 1
  !insertmacro Say $0 $Title ${LIGHT} ${PAD} 52 390 60 "Eden is removed."
  !insertmacro Say $0 $Text ${LIGHT} ${PAD} 112 368 80 "Thank you for trying it."
  !insertmacro NoButton 2
  !insertmacro NoButton 3
  !insertmacro Button 1 close "Close" 564
  nsDialogs::Show
FunctionEnd

Section "Uninstall"
  SetAutoClose true
  SetDetailsPrint textonly
  DetailPrint "Removing the program."
  SetDetailsPrint listonly
!ifdef PREVIEW
  Sleep 1500
!else
  !insertmacro FindData
  ; Needed once more below, after the program is gone.
  InitPluginsDir
  CopyFiles /SILENT "$INSTDIR\eden.exe" "$PLUGINSDIR\eden.exe"
  !insertmacro CloseEden "$INSTDIR\eden.exe"
  Delete "$INSTDIR\eden.new.exe"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\LICENSE.txt"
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
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete everything Eden saved?$\r$\n$\r$\nThat is your chats, memory, reminders, settings, skills, notes, API keys, sign-ins, the browser's history, calendar addresses and the speech models in $Data. This cannot be undone." /SD IDNO IDNO keep
  erase:
  ; Only what is Eden's own: the folder may hold other things.
  Delete "$Data\chats.db*"
  Delete "$Data\memory.db*"
  Delete "$Data\settings.toml"
  Delete "$Data\eden.log"
  Delete "$Data\eden.old.log"
  Delete "$Data\usage.json"
  Delete "$Data\shelf.json"
  Delete "$Data\connectors.json"
  Delete "$Data\habits.json"
  Delete "$Data\Eden.mcpb"
  RMDir /r "$Data\attached"
  RMDir /r "$Data\browser"
  RMDir /r "$Data\papers"
  RMDir /r "$Data\print"
  RMDir /r "$Data\replaced"
  ; If one of these is a link to another drive, only the link goes.
  RMDir "$Data\models"
  RMDir /r "$Data\models"
  RMDir "$Data\noca"
  RMDir /r "$Data\noca"
  RMDir /r "$Data\cache"
  RMDir "$Data"
  ; Eden knows by itself which keys and sign-ins it has saved.
  nsExec::Exec '"$PLUGINSDIR\eden.exe" --forget-keys'
  Pop $0
  RMDir /r "$LOCALAPPDATA\${ID}" ; the window's browser data
  keep:
!endif
SectionEnd
