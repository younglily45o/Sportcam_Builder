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
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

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
  Delete "${Directory}\RASTERLOTTIE-LICENSE.txt"
  Delete "${Directory}\LVGL-EXAMPLES-LICENSE.txt"
  Delete "${Directory}\Uninstall.exe"
  RMDir "${Directory}"
!macroend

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
  File "../assets/RASTERLOTTIE-LICENSE.txt"
  File "../assets/LVGL-EXAMPLES-LICENSE.txt"
  SetOutPath "$INSTDIR\docs"
  File "../docs/lvgl96-examples.md"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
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
    Delete "$SMPROGRAMS\${APP}.lnk"
    DeleteRegKey HKCU "${APP_KEY}"
  ${EndIf}
  !insertmacro RemoveFiles "$INSTDIR"
SectionEnd
