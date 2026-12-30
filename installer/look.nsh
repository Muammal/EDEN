; How Setup looks: a dark window with the sun on the left, which rises a little
; on every page, and Eden's own typeface and buttons. The buttons are the ones
; every Setup has, so the keyboard and screen readers work with them; only their
; faces are pictures.

!define NIGHT 12110A
!define CHARCOAL 2F2B1C
!define SUN FFE04A
!define LIGHT FFFFFF

!define WINDOW_WIDTH 700
!define WINDOW_HEIGHT 440
!define SKY 260 ; the width of the picture
!define PAD 36
!define BUTTONS 360 ; how far down the buttons are

Var Scale ; in percent: 100, 125, 150 or 200
Var Title
Var Strong
Var Text
Var Sky
Var Dialog

; Pixels at the present scaling.
!macro Px OUT VALUE
  IntOp ${OUT} ${VALUE} * $Scale
  IntOp ${OUT} ${OUT} / 100
!macroend
!define Px "!insertmacro Px"

!macro Pictures SCALE
  ${If} $Scale = ${SCALE}
    File "${ART}\${SCALE}\*.bmp"
  ${EndIf}
!macroend

!macro Font OUT SIZE WEIGHT
  ${Px} $0 ${SIZE}
  IntOp $0 0 - $0
  System::Call 'gdi32::CreateFontW(i r0, i 0, i 0, i 0, i ${WEIGHT}, i 0, i 0, i 0, i 1, i 0, i 0, i 5, i 0, w "Eden") p .s'
  Pop ${OUT}
!macroend

!macro Load OUT NAME
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\${NAME}.bmp", i 0, i 0, i 0, i 0x10) p .s'
  Pop ${OUT}
!macroend

; Gives a button a picture for a face. Its own frame, 4 pixels wide, is cut off,
; which only works in a button that does not paint through its parent.
!macro Face BUTTON NAME
  !insertmacro Load $1 "${NAME}"
  System::Call 'user32::GetWindowLongW(p ${BUTTON}, i -16) i .r2'
  IntOp $2 $2 | 0x04000080
  System::Call 'user32::SetWindowLongW(p ${BUTTON}, i -16, i r2)'
  System::Call 'uxtheme::SetWindowTheme(p ${BUTTON}, w " ", w " ")'
  SendMessage ${BUTTON} 0x00F7 0 $1
!macroend

!macro Place BUTTON X Y WIDTH HEIGHT
  ${Px} $1 ${X}
  ${Px} $2 ${Y}
  ${Px} $3 ${WIDTH}
  ${Px} $4 ${HEIGHT}
  IntOp $5 $3 + 4
  IntOp $6 $4 + 4
  System::Call 'gdi32::CreateRectRgn(i 4, i 4, i r5, i r6) p .r7'
  System::Call 'user32::SetWindowRgn(p ${BUTTON}, p r7, i 1)'
  IntOp $1 $1 - 4
  IntOp $2 $2 - 4
  IntOp $3 $3 + 8
  IntOp $4 $4 + 8
  System::Call 'user32::SetWindowPos(p ${BUTTON}, p 0, i r1, i r2, i r3, i r4, i 0x14)'
!macroend

; One of the three buttons at the bottom. ID is 1 for on, 2 for cancel, 3 for back.
!macro Button ID NAME TEXT X
  GetDlgItem $0 $HWNDPARENT ${ID}
  !insertmacro Face $0 ${NAME}
  !insertmacro Place $0 ${X} ${BUTTONS} ${WIDTH_${NAME}} 44
  SendMessage $0 ${WM_SETTEXT} 0 "STR:${TEXT}"
  EnableWindow $0 1
  ShowWindow $0 ${SW_SHOW}
!macroend

!macro NoButton ID
  GetDlgItem $0 $HWNDPARENT ${ID}
  ShowWindow $0 ${SW_HIDE}
!macroend

!macro Sun HEIGHT
  !insertmacro Load $1 "sun${HEIGHT}"
  SendMessage $Sky 0x0172 0 $1
!macroend

; Text on a page, with the place of its box.
!macro Say OUT FONT COLOR X Y WIDTH HEIGHT TEXT
  ${Px} $1 ${X}
  ${Px} $2 ${Y}
  ${Px} $3 ${WIDTH}
  ${Px} $4 ${HEIGHT}
  ${NSD_CreateLabel} $1 $2 $3 $4 "${TEXT}"
  Pop ${OUT}
  SendMessage ${OUT} ${WM_SETFONT} ${FONT} 0
  SetCtlColors ${OUT} ${COLOR} ${NIGHT}
!macroend

!macro Page HEIGHT
  !insertmacro Sun ${HEIGHT}
  nsDialogs::Create 1018
  Pop $Dialog
  SetCtlColors $Dialog ${LIGHT} ${NIGHT}
!macroend

; The page that shows the progress is Windows' own, so it is only recoloured.
!macro ProgressPage HEIGHT TITLE
  !insertmacro Sun ${HEIGHT}
  !insertmacro NoButton 1
  !insertmacro NoButton 2
  ; This one comes back by itself when something fails, so it goes out of sight.
  GetDlgItem $0 $HWNDPARENT 3
  System::Call 'user32::SetWindowPos(p r0, p 0, i -9999, i 0, i 0, i 0, i 0x15)'
  FindWindow $Dialog "#32770" "" $HWNDPARENT
  SetCtlColors $Dialog ${LIGHT} ${NIGHT}
  GetDlgItem $0 $Dialog 1016
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $Dialog 1027
  ShowWindow $0 ${SW_HIDE}
  GetDlgItem $0 $Dialog 1031
  ShowWindow $0 ${SW_HIDE}
  ${Px} $3 440
  ${Px} $4 350
  System::Call 'user32::SetWindowPos(p $Dialog, p 0, i 0, i 0, i r3, i r4, i 0x16)'
  ${Px} $1 ${PAD}
  ${Px} $2 52
  ${Px} $3 390
  ${Px} $4 60
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "${TITLE}", i 0x50000080, i r1, i r2, i r3, i r4, p $Dialog, p 0, p 0, p 0) p .r0'
  SendMessage $0 ${WM_SETFONT} $Title 0
  SetCtlColors $0 ${LIGHT} ${NIGHT}
  GetDlgItem $0 $Dialog 1006
  System::Call 'user32::SetWindowLongW(p r0, i -16, i 0x50000080)' ; lines may wrap
  ${Px} $2 112
  ${Px} $3 368
  ${Px} $4 52
  System::Call 'user32::SetWindowPos(p r0, p 0, i r1, i r2, i r3, i r4, i 0x14)'
  SendMessage $0 ${WM_SETFONT} $Text 0
  SetCtlColors $0 ${LIGHT} ${NIGHT}
  GetDlgItem $0 $Dialog 1004
  System::Call 'uxtheme::SetWindowTheme(p r0, w " ", w " ")'
  System::Call 'user32::GetWindowLongW(p r0, i -16) i .r5'
  IntOp $5 $5 & 0xFF7FFFFF ; no border
  System::Call 'user32::SetWindowLongW(p r0, i -16, i r5)'
  System::Call 'user32::SetWindowLongW(p r0, i -20, i 0)'
  ${Px} $2 180
  ${Px} $4 10
  System::Call 'user32::SetWindowPos(p r0, p 0, i r1, i r2, i r3, i r4, i 0x34)'
  System::Call 'gdi32::CreateRoundRectRgn(i 0, i 0, i r3, i r4, i r4, i r4) p .r5'
  System::Call 'user32::SetWindowRgn(p r0, p r5, i 1)'
  SendMessage $0 0x0409 0 0x0006C1F9 ; gold, as blue, green, red
  SendMessage $0 0x2001 0 0x001C2B2F ; charcoal
!macroend

; Stops with a reason and a button to close the window.
!macro Fail REASON
  ${IfNot} ${Silent}
    !insertmacro Button 2 close "Close" 564
  ${EndIf}
  SetDetailsPrint both
  Abort "${REASON}"
!macroend

; The parts that Setup and the uninstaller both need. UN is "" or "un.".
!macro Look UN
Function ${UN}onGUIInit
  InitPluginsDir
  Push $OUTDIR
  SetOutPath $PLUGINSDIR
  System::Call 'user32::GetDpiForSystem() i .r0'
  ${If} $0 >= 192
    StrCpy $Scale 200
  ${ElseIf} $0 >= 144
    StrCpy $Scale 150
  ${ElseIf} $0 >= 120
    StrCpy $Scale 125
  ${Else}
    StrCpy $Scale 100
  ${EndIf}
  !insertmacro Pictures 100
  !insertmacro Pictures 125
  !insertmacro Pictures 150
  !insertmacro Pictures 200
  File "${REPO}\installer\fonts\Eden-Regular.ttf"
  File "${REPO}\installer\fonts\Eden-Bold.ttf"
  Pop $0
  SetOutPath $0
  ; Only for this program, not for the whole computer.
  System::Call 'gdi32::AddFontResourceExW(w "$PLUGINSDIR\Eden-Regular.ttf", i 0x10, p 0)'
  System::Call 'gdi32::AddFontResourceExW(w "$PLUGINSDIR\Eden-Bold.ttf", i 0x10, p 0)'
  !insertmacro Font $Title 34 700
  !insertmacro Font $Strong 17 700
  !insertmacro Font $Text 16 400

  ; A night title bar with white letters.
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i 0x000A1112, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i 0x00FFFFFF, i 4)'
  SetCtlColors $HWNDPARENT ${LIGHT} ${NIGHT}

  ; The window, in the middle of the work area. What is not its content adds up
  ; to the difference between its two rectangles.
  System::Call 'user32::GetWindowRect(p $HWNDPARENT, @ r9)'
  System::Call '*$9(i .r1, i .r2, i .r3, i .r4)'
  System::Call 'user32::GetClientRect(p $HWNDPARENT, @ r9)'
  System::Call '*$9(i, i, i .r5, i .r6)'
  IntOp $3 $3 - $1
  IntOp $3 $3 - $5
  IntOp $4 $4 - $2
  IntOp $4 $4 - $6
  ${Px} $5 ${WINDOW_WIDTH}
  ${Px} $6 ${WINDOW_HEIGHT}
  IntOp $3 $3 + $5
  IntOp $4 $4 + $6
  System::Call 'user32::SystemParametersInfoW(i 0x30, i 0, @ r9, i 0)'
  System::Call '*$9(i .r5, i .r6, i .r7, i .r8)'
  IntOp $1 $5 + $7
  IntOp $1 $1 - $3
  IntOp $1 $1 / 2
  IntOp $2 $6 + $8
  IntOp $2 $2 - $4
  IntOp $2 $2 / 2
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r1, i r2, i r3, i r4, i 0x14)'

  ; The dotted line around a chosen button only shows after the Tab key.
  SendMessage $HWNDPARENT 0x0127 0x00010001 0
  ; The line and the small print at the bottom are not needed.
  !insertmacro NoButton 1028
  !insertmacro NoButton 1256
  !insertmacro NoButton 1035
  !insertmacro NoButton 1034
  !insertmacro NoButton -1
  ; Where the pages go.
  GetDlgItem $0 $HWNDPARENT 1018
  ${Px} $1 ${SKY}
  ${Px} $3 440
  ${Px} $4 350
  System::Call 'user32::SetWindowPos(p r0, p 0, i r1, i 0, i r3, i r4, i 0x14)'
  ${Px} $3 ${SKY}
  ${Px} $4 ${WINDOW_HEIGHT}
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x5000000E, i 0, i 0, i r3, i r4, p $HWNDPARENT, p 0, p 0, p 0) p .r0'
  StrCpy $Sky $0
FunctionEnd

Function ${UN}onGUIEnd
  System::Call 'gdi32::RemoveFontResourceExW(w "$PLUGINSDIR\Eden-Regular.ttf", i 0x10, p 0)'
  System::Call 'gdi32::RemoveFontResourceExW(w "$PLUGINSDIR\Eden-Bold.ttf", i 0x10, p 0)'
FunctionEnd
!macroend
