; Installer for the native FoxDen build. Same folder, uninstall entry and hooks as the earlier installer.
; makensis /DVERSION=x.y.z /DAPP=<foxden.exe> /DSERVICE=<foxden-service.exe> /DMCP=<foxden-mcp.exe> /DPAWNIO=<PawnIO_setup.exe> /DVBCABLE=<VB-CABLE pack folder> /DOUT=<setup.exe> packaging\native.nsi

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel admin

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include x64.nsh

Name "FoxDen"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\FoxDen"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "FoxDen"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "FoxDen"
VIAddVersionKey "FileDescription" "FoxDen setup"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FoxDen"
!define MUI_ICON "..\native\icons\icon.ico"
!define MUI_UNICON "..\native\icons\icon.ico"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION Launch
!ifndef VBCABLE
  !define VBCABLE "vbcable"
!endif
!if ! /FileExists "${VBCABLE}\VBCABLE_Setup_x64.exe"
  !error "VB-CABLE's pack is missing from ${VBCABLE}"
!endif

Var UpdateMode
Var Passive
; Run by the service as SYSTEM, which starts the app again itself in the person's session.
Var ByService

!include "installer-hooks.nsh"

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetRegView 64
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${Else}
    StrCpy $UpdateMode 0
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/P" $1
  ${IfNot} ${Errors}
    StrCpy $Passive 1
  ${Else}
    StrCpy $Passive 0
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/BYSERVICE" $1
  ${IfNot} ${Errors}
    StrCpy $ByService 1
  ${Else}
    StrCpy $ByService 0
  ${EndIf}
  ReadRegStr $0 HKLM "${UNINSTALL_KEY}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $1 $0 1
    ${If} $1 == '"'
      StrCpy $0 $0 -1 1
    ${EndIf}
    StrCpy $INSTDIR $0
  ${EndIf}
FunctionEnd

; Only a folder named FoxDen, so locking its permissions never touches anything else.
Function .onVerifyInstDir
  ${GetFileName} "$INSTDIR" $0
  ${If} $0 != "FoxDen"
    Abort
  ${EndIf}
FunctionEnd

Function SkipIfPassive
  ${If} $Passive = 1
    Abort
  ${EndIf}
FunctionEnd

; Explorer starts the app as the signed-in user, not elevated like the installer.
Function Launch
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\foxden.exe"'
FunctionEnd

Function .onInstSuccess
  ${If} $UpdateMode = 1
  ${AndIf} $ByService <> 1
    Call Launch
  ${EndIf}
FunctionEnd

; A silent update that fails would otherwise leave the app closed with nothing on screen.
; The service, started again, starts the app for the person who asked.
Function .onInstFailed
  ${If} $ByService = 1
    nsExec::Exec '"$INSTDIR\foxden-service.exe" start'
  ${ElseIf} $UpdateMode = 1
    Call Launch
  ${EndIf}
FunctionEnd

Function un.onInit
  SetRegView 64
  StrCpy $UpdateMode 0
FunctionEnd

Section "FoxDen" Main
  SectionIn RO
  SetShellVarContext all
  !insertmacro NSIS_HOOK_PREINSTALL
  SetOutPath "$INSTDIR"
  !insertmacro LOCK_INSTDIR
  File "/oname=foxden.exe" "${APP}"
  File "/oname=foxden-service.exe" "${SERVICE}"
  File "/oname=foxden-mcp.exe" "${MCP}"
  File "/oname=PawnIO_setup.exe" "${PAWNIO}"
  File "/oname=LICENSE.txt" "..\LICENSE"
  File "/oname=NOTICE.txt" "..\NOTICE"
  File "/oname=THIRD_PARTY_NOTICES.txt" "..\THIRD_PARTY_NOTICES.txt"
  ; VB-Audio's pack as published, so the app can install VB-CABLE later too.
  SetOutPath "$INSTDIR\vbcable"
  File /r "${VBCABLE}\*.*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "FoxDen"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" '"$INSTDIR\foxden.exe"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "FoxDen"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "MainBinaryName" "foxden.exe"
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "EstimatedSize" $0

  CreateShortcut "$SMPROGRAMS\FoxDen.lnk" "$INSTDIR\foxden.exe"
  !insertmacro NSIS_HOOK_POSTINSTALL
SectionEnd

; The service skips VB-Audio's setup when VB-CABLE is already there. Updates never add it.
Section "Virtual microphone (VB-CABLE by VB-Audio)" Vmic
  ${If} $UpdateMode <> 1
    DetailPrint "Installing VB-CABLE with VB-Audio's setup"
    nsExec::ExecToLog '"$INSTDIR\foxden-service.exe" vcable install'
    Pop $0
    ${If} $0 != 0
      DetailPrint "VB-CABLE was not installed ($0); it can be installed later from FoxDen's Audio tab"
    ${EndIf}
    ; VB-Audio asks for a restart after every install of VB-CABLE.
    ReadRegDWORD $1 HKLM "SOFTWARE\FoxDen\RestartPending" "VBCABLE"
    ${If} $1 = 1
      SetRebootFlag true
    ${EndIf}
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Vmic} "VB-CABLE, a virtual audio cable by VB-Audio Software, installed unchanged for FoxDen's virtual microphone. It is donationware: if you find it useful, support it at vb-audio.com/Cable."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  SetShellVarContext all
  ReadRegDWORD $2 HKLM "SOFTWARE\FoxDen" "VirtualMicInstalled"
  !insertmacro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /T /IM foxden.exe'
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM foxden-mcp.exe'
  Delete "$INSTDIR\foxden.exe"
  Delete "$INSTDIR\foxden-service.exe"
  Delete "$INSTDIR\foxden-mcp.exe"
  Delete "$INSTDIR\PawnIO_setup.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.txt"
  RMDir /r "$INSTDIR\vbcable"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\FoxDen.lnk"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
  ; VB-Audio asks for a restart after removing VB-CABLE too.
  ${If} $UpdateMode <> 1
    ReadRegDWORD $1 HKLM "SOFTWARE\FoxDen\RestartPending" "VBCABLE"
    ${If} $2 = 1
    ${AndIf} $1 = 1
      MessageBox MB_YESNO|MB_ICONQUESTION "VB-CABLE was removed. Restart Windows now to finish?" /SD IDNO IDNO +2
      Reboot
    ${EndIf}
  ${EndIf}
SectionEnd
