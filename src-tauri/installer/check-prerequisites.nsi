; Run from the source tree using makensis /DOUTPUT=<absolute-path-to-test.exe>.
; This probe tests the release hooks without installing or removing system components.
Unicode true
RequestExecutionLevel user
SilentInstall silent
OutFile "${OUTPUT}"
!include LogicLib.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include "prerequisites.nsh"
Section
  FileOpen $0 "$EXEDIR\prerequisites-test.log" w
  Call SI_CheckVC
  FileWrite $0 "VC=$R0 version=$R1$\r$\n"
  Call SI_CheckWebView
  FileWrite $0 "WebView2=$R0 version=$R1$\r$\n"
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  !insertmacro SI_Download "${SI_VC_URL}" "vc_redist.x64.exe" "VC_redist.x64.exe"
  FileWrite $0 "VC download=$R3$\r$\n"
  StrCmp $R3 "0" 0 fail
  IfFileExists "$PLUGINSDIR\vc_redist.x64.exe" 0 fail
  !insertmacro SI_Download "${SI_WV_URL}" "MicrosoftEdgeWebview2Setup.exe" "MicrosoftEdgeUpdateSetup.exe"
  FileWrite $0 "WebView2 download=$R3$\r$\n"
  StrCmp $R3 "0" 0 fail
  IfFileExists "$PLUGINSDIR\MicrosoftEdgeWebview2Setup.exe" 0 fail
  !insertmacro SI_Download "${SI_WV_URL}" "negative.exe" "wrong-filename.exe"
  FileWrite $0 "wrong product rejected=$R3$\r$\n"
  StrCmp $R3 "13" 0 fail
  FileClose $0
  SetErrorLevel 0
  Quit
  fail:
    SetErrorLevel 1
    FileClose $0
SectionEnd
