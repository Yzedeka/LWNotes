; LW Notes native installer (NSIS)
Unicode true

!include "MUI2.nsh"

!define APP_NAME "LW Notes"
!define APP_VERSION "0.2.0"
!define APP_PUBLISHER "Zeax, ORG"
!define APP_EXE "lw-notes.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\LWNotes"
!define ASSOC_PROGID "LWNote"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\LW Notes Setup ${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\LW Notes"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
ShowInstDetails show
ShowUninstDetails show
BrandingText "LW Notes — native sticky notes by Zeax, ORG"
Icon "..\assets\icon.ico"
UninstallIcon "..\assets\icon.ico"

VIProductVersion "0.2.0.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "FileDescription" "LW Notes installer"
VIAddVersionKey "FileVersion" "0.2.0.0"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "LegalCopyright" "Copyright (c) Zeax, ORG"

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch LW Notes"
!define MUI_FINISHPAGE_LINK "LW Notes on GitHub"
!define MUI_FINISHPAGE_LINK_LOCATION "https://github.com/Yzedeka/LWNotes"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

LangString DESC_SecMain ${LANG_ENGLISH} "LW Notes itself, Start Menu shortcut and .lw file association."
LangString DESC_SecDesktop ${LANG_ENGLISH} "Create a shortcut to LW Notes on the desktop."

Section "LW Notes" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "..\target\release\${APP_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\LW Notes"
  CreateShortcut "$SMPROGRAMS\LW Notes\LW Notes.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\LW Notes\Uninstall LW Notes.lnk" "$INSTDIR\uninstall.exe"

  ; .lw file association (per user)
  WriteRegStr HKCU "Software\Classes\.lw" "" "${ASSOC_PROGID}"
  WriteRegStr HKCU "Software\Classes\${ASSOC_PROGID}" "" "LW Notes sticky note"
  WriteRegStr HKCU "Software\Classes\${ASSOC_PROGID}\DefaultIcon" "" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "Software\Classes\${ASSOC_PROGID}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

  ; Add/Remove Programs entry
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\LW Notes.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} $(DESC_SecMain)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  Delete "$DESKTOP\LW Notes.lnk"
  Delete "$SMPROGRAMS\LW Notes\LW Notes.lnk"
  Delete "$SMPROGRAMS\LW Notes\Uninstall LW Notes.lnk"
  RMDir "$SMPROGRAMS\LW Notes"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ; Remove only our own file association keys.
  DeleteRegKey HKCU "Software\Classes\${ASSOC_PROGID}"
  DeleteRegKey HKCU "Software\Classes\.lw"
  DeleteRegKey HKCU "${UNINST_KEY}"
  ; Also remove the optional Start with Windows entry.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "LW Notes"

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
