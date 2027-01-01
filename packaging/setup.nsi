Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
Name "TinyWispr"
OutFile "..\dist\TinyWispr-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\TinyWispr"
Icon "..\icons\icon.ico"
!include "MUI2.nsh"
!include "x64.nsh"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TinyWispr"
!define WV "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\TinyWispr.exe"
!define MUI_FINISHPAGE_TEXT "Click Finish to open TinyWispr. In a text field, hold F8, wait for Listening, speak and release. Press Esc to cancel."
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!macro checkRunning
check:
 FindWindow $0 "TinyWisprEngineV6"
 StrCmp $0 0 0 busy
 FindWindow $0 "TinyWisprTrialV1"
 StrCmp $0 0 done
busy:
 MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Quit TinyWispr from the tray and close the trial, then retry." /SD IDCANCEL IDRETRY check
 SetErrorLevel 2
 Abort
done:
!macroend
Section
 !insertmacro checkRunning
 ${IfNot} ${RunningX64}
  MessageBox MB_ICONSTOP "Windows x64 is required." /SD IDOK
  SetErrorLevel 3
  Abort
 ${EndIf}
 SetRegView 32
 ReadRegStr $0 HKLM "${WV}" "pv"
 StrCmp $0 "" 0 ready
 ReadRegStr $0 HKCU "${WV}" "pv"
 StrCmp $0 "" 0 ready
 MessageBox MB_ICONSTOP "Install the Microsoft Edge WebView2 Runtime for x64, then run setup again. See the TinyWispr README for the offline installer." /SD IDOK
 SetErrorLevel 4
 Abort
ready:
 SetOutPath "$INSTDIR"
 File "..\target\release\TinyWispr.exe"
 File "..\target\release\TinyWispr-Trial.exe"
 SetOverwrite off
 File "dictionary.json"
 SetOverwrite on
 SetOutPath "$INSTDIR\models"
 File "..\target\models\en-ru-uk.tzf"
 File "..\target\models\silero_vad.onnx"
 SetOutPath "$INSTDIR\licenses"
 File /oname=Apache-2.0.txt "..\vendor\tinyasr\LICENSE"
 File "..\licenses\Silero-VAD.txt"
 File "..\licenses\NOTICE.md"
 SetOutPath "$INSTDIR"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 CreateShortcut "$SMPROGRAMS\TinyWispr.lnk" "$INSTDIR\TinyWispr.exe"
 CreateShortcut "$SMPROGRAMS\TinyWispr Voice Trial.lnk" "$INSTDIR\TinyWispr-Trial.exe"
 WriteRegStr HKCU "${UNKEY}" "DisplayName" "TinyWispr"
 WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "0.7.0"
 WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\TinyWispr.exe"
 WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
 WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd
Section "Uninstall"
 !insertmacro checkRunning
 SetRegView 32
 Delete "$INSTDIR\TinyWispr.exe"
 Delete "$INSTDIR\TinyWispr-Trial.exe"
 Delete "$SMPROGRAMS\TinyWispr.lnk"
 Delete "$SMPROGRAMS\TinyWispr Voice Trial.lnk"
 DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TinyWispr"
 DeleteRegKey HKCU "${UNKEY}"
 Delete "$INSTDIR\models\en-ru-uk.tzf"
 Delete "$INSTDIR\models\silero_vad.onnx"
 RMDir "$INSTDIR\models"
 Delete "$INSTDIR\licenses\Apache-2.0.txt"
 Delete "$INSTDIR\licenses\Silero-VAD.txt"
 Delete "$INSTDIR\licenses\NOTICE.md"
 RMDir "$INSTDIR\licenses"
 Delete "$INSTDIR\Uninstall.exe"
 RMDir "$INSTDIR"
SectionEnd
