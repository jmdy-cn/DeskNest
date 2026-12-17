Unicode true
RequestExecutionLevel user
ManifestDPIAware true
ManifestSupportedOS all
SetCompressor /SOLID zlib
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"

; Test builds use a unique ID for every path, shortcut and registry value.
!ifndef PRODUCT_ID
  !define PRODUCT_ID "DeskNest"
  !define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
!else
  !define RUNKEY "Software\${PRODUCT_ID}"
!endif
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_ID}"
!define DEST "$LOCALAPPDATA\Programs\${PRODUCT_ID}"
!define LINK "$SMPROGRAMS\${PRODUCT_ID}.lnk"
!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"
Name "DeskNest ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "${DEST}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "DeskNest"
VIAddVersionKey "FileDescription" "DeskNest Setup (Windows x64)"
VIAddVersionKey "LegalCopyright" "DeskNest contributors"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!define MUI_WELCOMEPAGE_TEXT "$(Welcome)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString Welcome ${LANG_ENGLISH} "Install DeskNest for your account only.$\r$\n$\r$\nLocation: $INSTDIR$\r$\n$\r$\nA Start menu shortcut will be added. Startup at sign-in stays unchanged. Close DeskNest from the tray before switching copies."
LangString Welcome ${LANG_SIMPCHINESE} "仅为当前用户安装 DeskNest。$\r$\n$\r$\n安装位置：$INSTDIR$\r$\n$\r$\n安装后可从开始菜单打开，开机自启设置保持不变。切换版本前，请先从托盘退出已运行的 DeskNest。"
LangString Unsupported ${LANG_ENGLISH} "DeskNest requires Windows 10 or 11 x64."
LangString Unsupported ${LANG_SIMPCHINESE} "DeskNest 需要 Windows 10 或 11 x64。"
LangString Occupied ${LANG_ENGLISH} "The installation folder, shortcut or registration is already in use. Uninstall the previous version or check $INSTDIR. No files were replaced."
LangString Occupied ${LANG_SIMPCHINESE} "安装位置、快捷方式或注册信息已存在。请先卸载已安装的版本或检查 $INSTDIR。未覆盖原文件。"
LangString un.WrongPath ${LANG_ENGLISH} "The registered installation could not be verified. No files were removed."
LangString un.WrongPath ${LANG_SIMPCHINESE} "无法核对安装位置。未删除任何文件。"
LangString un.Busy ${LANG_ENGLISH} "Cannot remove DeskNest.exe. Quit DeskNest from the tray and try again."
LangString un.Busy ${LANG_SIMPCHINESE} "无法移除 DeskNest.exe。请先从托盘退出程序，再重试。"

Function .onInit
  SetShellVarContext current
  SetRegView 64
  StrCpy $INSTDIR "${DEST}"
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${RunningX64}
    MessageBox MB_ICONSTOP|MB_OK "$(Unsupported)" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section "DeskNest"
  ; Reserve a new directory. Do not overwrite a portable copy or adopt its data.
  StrCpy $INSTDIR "${DEST}"
  System::Call 'advapi32::RegOpenKeyExW(p 0x80000001, w "${KEY}", i 0, i 0x20119, *p .r1) i.r0'
  ${If} $0 == 0
    System::Call 'advapi32::RegCloseKey(p r1)'
    Goto occupied
  ${EndIf}
  IntCmp $0 2 +2
    Goto occupied
  IfFileExists "${LINK}" occupied
  CreateDirectory "$LOCALAPPDATA\Programs"
  System::Call 'kernel32::CreateDirectoryW(w "$INSTDIR", p 0) i.r0'
  IntCmp $0 0 occupied
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors failed
  SetOverwrite off
  File "${PAYLOAD}\DeskNest.exe"
  File "${PAYLOAD}\LICENSE"
  File "${PAYLOAD}\THIRD-PARTY.txt"
  File "${PAYLOAD}\USER_GUIDE.md"
  IfErrors failed
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortCut "${LINK}" "$INSTDIR\DeskNest.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "DeskNest"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "DeskNest contributors"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\DeskNest.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "URLInfoAbout" "https://github.com/jmdy-cn/DeskNest"
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  IfErrors failed
  Goto done
failed:
  DeleteRegKey HKCU "${KEY}"
  Delete "${LINK}"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\DeskNest.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\USER_GUIDE.md"
  SetOutPath "$TEMP"
  RMDir "$INSTDIR"
  Abort
occupied:
  MessageBox MB_ICONSTOP|MB_OK "$(Occupied)" /SD IDOK
  Abort
done:
SectionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  ${If} $INSTDIR != "${DEST}"
  ${OrIf} $INSTDIR != $0
    MessageBox MB_ICONSTOP|MB_OK "$(un.WrongPath)" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ClearErrors
  Delete "$INSTDIR\DeskNest.exe"
  IfErrors 0 +3
    MessageBox MB_ICONSTOP|MB_OK "$(un.Busy)" /SD IDOK
    Abort
  ReadRegStr $0 HKCU "${RUNKEY}" "${PRODUCT_ID}"
  ${If} $0 == '"$INSTDIR\DeskNest.exe"'
    DeleteRegValue HKCU "${RUNKEY}" "${PRODUCT_ID}"
  ${EndIf}
  Delete "${LINK}"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\USER_GUIDE.md"
  Delete "$INSTDIR\Uninstall.exe"
  DeleteRegKey HKCU "${KEY}"
  ; Never recurse into user files or touch the profile or any mapped folder.
  RMDir "$INSTDIR"
SectionEnd
