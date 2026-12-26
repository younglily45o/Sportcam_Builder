; Pass absolute paths for APP_EXE, EDITOR_EXE and SETUP_FILE, and the Cargo package VERSION.
!include "MUI2.nsh"
!include "x64.nsh"

!if /FileExists "${NSISDIR}/Stubs/lzma_solid-amd64-unicode"
  Target amd64-unicode
!else
  Unicode true
!endif
SetCompressor /SOLID lzma
RequestExecutionLevel user

!define APP "Sportcam Builder"
!define APP_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\SportcamBuilder"
Name "${APP}"
Caption "${APP} ${VERSION}"
OutFile "${SETUP_FILE}"
; /D= takes precedence. Resolve the previous location in the 64-bit registry view.
InstallDir ""
Var PreviousDir
BrandingText "${APP} ${VERSION}"
!define MUI_ICON "../assets/sportcam-builder.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\sportcam-editor.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(LaunchEditor)"
; MUI's second finish-page checkbox accepts an action callback.
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(DesktopShortcut)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE FinishOptions
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString LaunchEditor ${LANG_ENGLISH} "Launch Sportcam Builder"
LangString LaunchEditor ${LANG_SIMPCHINESE} "启动 Sportcam Builder"
LangString DesktopShortcut ${LANG_ENGLISH} "Create a desktop shortcut"
LangString DesktopShortcut ${LANG_SIMPCHINESE} "创建桌面快捷方式"

LangString Requires64 ${LANG_ENGLISH} "Sportcam Builder requires 64-bit Windows."
LangString Requires64 ${LANG_SIMPCHINESE} "Sportcam Builder 需要 64 位 Windows。"

LangString BadDirectory ${LANG_ENGLISH} "Could not create the installation directory. Choose a writable folder."
LangString BadDirectory ${LANG_SIMPCHINESE} "无法创建安装目录，请选择有写入权限的文件夹。"
LangString NameCollision ${LANG_ENGLISH} "The destination already contains a file with the same name as an application file. Choose another folder."
LangString NameCollision ${LANG_SIMPCHINESE} "目标目录中已有与程序文件同名的文件，请选择其他目录。"
LangString MoveFailed ${LANG_ENGLISH} "Could not remove the previous installation. Close Sportcam Builder and try again."
LangString MoveFailed ${LANG_SIMPCHINESE} "无法移除原安装。请关闭 Sportcam Builder 后重试。"

!macro RemoveFiles Directory
  Delete "${Directory}\sportcam-builder.exe"
  Delete "${Directory}\sportcam-editor.exe"
  Delete "${Directory}\README.md"
  Delete "${Directory}\LICENSE"
  Delete "${Directory}\Sportcam_RGB332.xmc"
  Delete "${Directory}\docs\lvgl96-examples.md"
  RMDir "${Directory}\docs"
  Delete "${Directory}\CPUI-LICENSE.txt"
  Delete "${Directory}\Montserrat-OFL.txt"
  Delete "${Directory}\RASTERLOTTIE-LICENSE.txt"
  Delete "${Directory}\LVGL-EXAMPLES-LICENSE.txt"
  Delete "${Directory}\Uninstall.exe"
  RMDir "${Directory}"
!macroend

Function CreateDesktopShortcut
  SetOutPath "$INSTDIR"
  ClearErrors
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\sportcam-editor.exe"
  ${IfNot} ${Errors}
    WriteRegDWORD HKCU "${APP_KEY}" "DesktopShortcut" 1
  ${EndIf}
FunctionEnd

Function FinishOptions
  SendMessage $mui.FinishPage.ShowReadme ${BM_GETCHECK} 0 0 $0
  ${If} $0 == ${BST_UNCHECKED}
    ReadRegDWORD $0 HKCU "${APP_KEY}" "DesktopShortcut"
    ${If} $0 == 1
      Delete "$DESKTOP\${APP}.lnk"
      DeleteRegValue HKCU "${APP_KEY}" "DesktopShortcut"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(Requires64)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetRegView 64
  ReadRegStr $PreviousDir HKCU "${APP_KEY}" "InstallLocation"
  ${If} $INSTDIR == ""
    StrCpy $INSTDIR $PreviousDir
    ${If} $INSTDIR == ""
      StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${APP}"
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Sportcam Builder"
  SetShellVarContext current
  SetRegView 64
  ; GetFullPathName requires an existing path, including its parent directories.
  ClearErrors
  CreateDirectory "$INSTDIR"
  GetFullPathName $1 "$INSTDIR"
  ${If} ${Errors}
  ${OrIf} $1 == ""
    MessageBox MB_OK|MB_ICONSTOP "$(BadDirectory)" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  StrCpy $INSTDIR $1
  ${If} $PreviousDir != ""
    GetFullPathName $PreviousDir "$PreviousDir"
  ${EndIf}
  ${If} $PreviousDir != $INSTDIR
    ${If} ${FileExists} "$INSTDIR\sportcam-builder.exe"
    ${OrIf} ${FileExists} "$INSTDIR\sportcam-editor.exe"
    ${OrIf} ${FileExists} "$INSTDIR\README.md"
    ${OrIf} ${FileExists} "$INSTDIR\LICENSE"
    ${OrIf} ${FileExists} "$INSTDIR\Sportcam_RGB332.xmc"
    ${OrIf} ${FileExists} "$INSTDIR\docs\lvgl96-examples.md"
    ${OrIf} ${FileExists} "$INSTDIR\CPUI-LICENSE.txt"
    ${OrIf} ${FileExists} "$INSTDIR\Montserrat-OFL.txt"
    ${OrIf} ${FileExists} "$INSTDIR\RASTERLOTTIE-LICENSE.txt"
    ${OrIf} ${FileExists} "$INSTDIR\LVGL-EXAMPLES-LICENSE.txt"
    ${OrIf} ${FileExists} "$INSTDIR\Uninstall.exe"
      MessageBox MB_OK|MB_ICONSTOP "$(NameCollision)" /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
  SetOutPath "$INSTDIR"
  File "/oname=sportcam-builder.exe" "${APP_EXE}"
  File "/oname=sportcam-editor.exe" "${EDITOR_EXE}"
  File "../README.md"
  File "../LICENSE"
  File "../assets/Sportcam_RGB332.xmc"
  File "../assets/CPUI-LICENSE.txt"
  File "/oname=Montserrat-OFL.txt" "../assets/fonts/OFL.txt"
  File "../assets/RASTERLOTTIE-LICENSE.txt"
  File "../assets/LVGL-EXAMPLES-LICENSE.txt"
  SetOutPath "$INSTDIR\docs"
  File "../docs/lvgl96-examples.md"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  ; Remember an installed shortcut before the previous uninstaller removes it.
  ReadRegDWORD $2 HKCU "${APP_KEY}" "DesktopShortcut"
  ; On relocation, retire the old version using its own file list.
  ${If} $PreviousDir != ""
  ${AndIf} $PreviousDir != $INSTDIR
  ${AndIf} ${FileExists} "$PreviousDir\Uninstall.exe"
    ClearErrors
    ExecWait '"$PreviousDir\Uninstall.exe" /S _?=$PreviousDir' $0
    ${If} ${Errors}
    ${OrIf} $0 != 0
      !insertmacro RemoveFiles "$INSTDIR"
      MessageBox MB_OK|MB_ICONSTOP "$(MoveFailed)" /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
    Delete "$PreviousDir\Uninstall.exe"
    RMDir "$PreviousDir"
    ${If} ${Silent}
    ${AndIf} $2 == 1
      Call CreateDesktopShortcut
    ${EndIf}
  ${EndIf}
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\sportcam-editor.exe"
  WriteRegStr HKCU "${APP_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${APP_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${APP_KEY}" "DisplayIcon" "$INSTDIR\sportcam-builder.exe"
  WriteRegStr HKCU "${APP_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${APP_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${APP_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APP_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $PreviousDir HKCU "${APP_KEY}" "InstallLocation"
  ${If} $PreviousDir == $INSTDIR
    ReadRegDWORD $0 HKCU "${APP_KEY}" "DesktopShortcut"
    ${If} $0 == 1
      Delete "$DESKTOP\${APP}.lnk"
    ${EndIf}
    Delete "$SMPROGRAMS\${APP}.lnk"
    DeleteRegKey HKCU "${APP_KEY}"
  ${EndIf}
  !insertmacro RemoveFiles "$INSTDIR"
SectionEnd
