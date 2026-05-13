!include "MUI2.nsh"

Name "Velvet"
OutFile "..\Velvet-windows-x86_64.exe"
InstallDir "$PROGRAMFILES64\Velvet"
InstallDirRegKey HKLM "Software\Velvet" "InstallDir"
RequestExecutionLevel admin

!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Velvet" SecMain
  SetOutPath "$INSTDIR"
  File "..\target\dx\velvet\release\windows\app\velvet.exe"
  SetOutPath "$INSTDIR\assets"
  File "..\target\dx\velvet\release\windows\app\assets\*.*"

  CreateDirectory "$SMPROGRAMS\Velvet"
  CreateShortcut "$SMPROGRAMS\Velvet\Velvet.lnk" "$INSTDIR\velvet.exe"
  CreateShortcut "$DESKTOP\Velvet.lnk" "$INSTDIR\velvet.exe"

  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet" "DisplayName" "Velvet"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet" "Publisher" "Velvet"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet" "NoRepair" 1
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\velvet.exe"
  Delete "$INSTDIR\assets\*.*"
  RMDir "$INSTDIR\assets"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Velvet\Velvet.lnk"
  RMDir "$SMPROGRAMS\Velvet"
  Delete "$DESKTOP\Velvet.lnk"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Velvet"
  DeleteRegKey HKLM "Software\Velvet"
SectionEnd
