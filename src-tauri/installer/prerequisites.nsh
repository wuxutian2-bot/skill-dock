; The Tauri WebView2 section is intentionally skipped. Both downloads below
; use the same Microsoft publisher check and post-install verification.
!include "WinVer.nsh"
!define SI_VC_MIN "14.44.35211.0"
!define SI_WV_KEY "SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define SI_VC_URL "https://aka.ms/vc14/vc_redist.x64.exe"
!define SI_WV_URL "https://go.microsoft.com/fwlink/p/?LinkId=2124703"

; These checks return 1 or 0 in $R0. The NSIS stub is x86, the app is x64.
Function SI_CheckVC
  StrCpy $R0 0
  ${GetFileVersion} "$WINDIR\Sysnative\vcruntime140.dll" $R1
  ${VersionCompare} "$R1" "${SI_VC_MIN}" $R2
  ${If} $R1 == ""
  ${OrIf} $R2 == 2
    Return
  ${EndIf}
  ${GetFileVersion} "$WINDIR\Sysnative\vcruntime140_1.dll" $R1
  ${VersionCompare} "$R1" "${SI_VC_MIN}" $R2
  ${If} $R1 != ""
  ${AndIf} $R2 != 2
    StrCpy $R0 1
  ${EndIf}
FunctionEnd

Function SI_CheckWebView
  StrCpy $R0 0
  SetRegView 32
  ReadRegStr $R1 HKLM "${SI_WV_KEY}" "pv"
  SetRegView 64
  ${If} $R1 == ""
  ${OrIf} $R1 == "0.0.0.0"
    ReadRegStr $R1 HKCU "${SI_WV_KEY}" "pv"
  ${EndIf}
  ${If} $R1 != ""
  ${AndIf} $R1 != "0.0.0.0"
    StrCpy $R0 1
  ${EndIf}
FunctionEnd

; Use only constant URL and file names in the PowerShell command.
; Keep the extracted files private to this installer and never run an unverified download.
!macro SI_Download URL FILE ORIGINAL
  nsExec::ExecToLog /TIMEOUT=180000 `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -Command "$$ErrorActionPreference='Stop'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; $$file=[IO.Path]::GetFullPath('${FILE}'); (New-Object Net.WebClient).DownloadFile('${URL}', $$file); $$s=Get-AuthenticodeSignature -LiteralPath $$file; if ($$s.Status -ne 'Valid' -or $$s.SignerCertificate.GetNameInfo('SimpleName',$$false) -ne 'Microsoft Corporation' -or (Get-Item -LiteralPath $$file).VersionInfo.OriginalFilename -ne '${ORIGINAL}') {exit 13}; exit 0"`
  Pop $R3
!macroend

!macro SI_Require ID LABEL URL FILE ORIGINAL ARGS
  si_check_${ID}:
    DetailPrint "正在检测 ${LABEL}…"
    Call SI_Check${ID}
    ${If} $R0 == 1
      DetailPrint "${LABEL} 已就绪。"
      Goto si_done_${ID}
    ${EndIf}
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    DetailPrint "正在从微软下载并验证 ${LABEL}，请保持联网…"
    !insertmacro SI_Download "${URL}" "${FILE}" "${ORIGINAL}"
    ${If} $R3 == "0"
      DetailPrint "正在安装 ${LABEL}，如有系统授权提示，请确认发布者为 Microsoft Corporation。"
      ClearErrors
      ExecWait '"$PLUGINSDIR\${FILE}" ${ARGS}' $R3
      ${If} ${Errors}
        StrCpy $R3 "启动失败"
      ${EndIf}
    ${EndIf}
    Delete "$PLUGINSDIR\${FILE}"
    SetOutPath "$INSTDIR"
    ${If} $R3 == "3010"
    ${OrIf} $R3 == "1641"
      SetRebootFlag true
    ${EndIf}
    Call SI_Check${ID}
    ${If} $R0 != 1
      DetailPrint "${LABEL} 未就绪，返回值 $R3。"
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${LABEL} 未就绪（返回值 $R3）。$\r$\n请检查网络连接和系统授权。若提示需要重启，请重启后重新运行安装包。$\r$\n也可从微软手动安装后重试。$\r$\n${URL}" /SD IDCANCEL IDRETRY si_check_${ID}
      Abort "未能安装 ${LABEL}，已停止安装 SkillIsland。"
    ${EndIf}
    DetailPrint "${LABEL} 安装完成。"
  si_done_${ID}:
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "请使用 Windows 10 或 Windows 11 的 64 位版本。" /SD IDOK
    Abort
  ${EndIf}
  !insertmacro SI_Require VC "Visual C++ x64 运行库" "${SI_VC_URL}" "vc_redist.x64.exe" "VC_redist.x64.exe" "/install /quiet /norestart"
  !insertmacro SI_Require WebView "Microsoft Edge WebView2" "${SI_WV_URL}" "MicrosoftEdgeWebview2Setup.exe" "MicrosoftEdgeUpdateSetup.exe" "/silent /install"
  ClearErrors
!macroend
