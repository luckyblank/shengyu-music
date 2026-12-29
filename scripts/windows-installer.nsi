Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 32
AllowRootDirInstall false

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "Win\COM.nsh"
!include "FileFunc.nsh"
!include "WinMessages.nsh"
!ifndef APP_VERSION
    !error "Use scripts\build-installer.ps1 to build the installer"
!endif

!define APP_NAME "声屿音乐"
!define APP_EXE "shengyu.exe"
!define UNINSTALLER "Uninstall-Shengyu.exe"
!define APP_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ShengyuMusicRust"
!define SHORTCUT "${APP_NAME}.lnk"
!define LEGACY_SHORTCUT "${APP_NAME} · 夜航.lnk"
!define LINK "https://github.com/luckyblank/shengyu-music"

Name "${APP_NAME}"
OutFile "${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Shengyu Music"
BrandingText "${APP_NAME}  ${APP_VERSION}"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=2052 "FileDescription" "声屿音乐 Windows 安装程序"
VIAddVersionKey /LANG=2052 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=2052 "LegalCopyright" "声屿音乐"
VIAddVersionKey /LANG=2052 "CompanyName" "声屿音乐"

!define MUI_ICON "..\build\icon.ico"
!define MUI_UNICON "..\build\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${WIZARD_ART}"
!define MUI_WELCOMEFINISHPAGE_BITMAP_STRETCH "FitControl"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "欢迎安装声屿音乐"
!define MUI_WELCOMEPAGE_TEXT "${APP_NAME}  ${APP_VERSION}$\r$\n$\r$\n点击“下一步”选择安装目录和快捷方式。$\r$\n$\r$\n升级前，请先退出正在运行的声屿音乐。你的曲库、歌词和播放记录会保留。"
!insertmacro MUI_PAGE_WELCOME
!define MUI_DIRECTORYPAGE_TEXT_TOP "输入安装路径，或点击“浏览”选择文件夹。$\r$\n请使用当前用户可写的独立目录。"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckDirectory
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_COMPONENTSPAGE_TEXT_TOP "选择希望创建的快捷方式。稍后也可以从安装目录直接启动播放器。"
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowInstallProgress
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "声屿音乐已安装"
!define MUI_FINISHPAGE_TEXT "已完成安装。打开“发现音乐”可以浏览抖音热歌中文精选，按 F11 可切换全屏。"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "启动声屿音乐"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
SetFont /LANG=${LANG_SIMPCHINESE} "Microsoft YaHei UI" 9

Var Previous
Var NoLinks
Var InstallProgressBar
Var InstallProgressText

; NSIS's stock bar counts script instructions, while its extraction status
; reports the current file. Give the visible bar and number one shared value.
; Keep the engine's controls hidden so its automatic updates cannot overwrite
; a completed stage, including when a shortcut section is not selected.
!macro InstallProgress Percent Status
  ${If} $InstallProgressBar P<> 0
  ${AndIf} $InstallProgressText P<> 0
    SendMessage $mui.InstFilesPage ${WM_SETREDRAW} 0 0
    SendMessage $InstallProgressBar ${PBM_SETPOS} ${Percent} 0
    SendMessage $InstallProgressText ${WM_SETTEXT} 0 "STR:${Status} ${Percent}%"
    SendMessage $mui.InstFilesPage ${WM_SETREDRAW} 1 0
    System::Call 'user32::RedrawWindow(p $mui.InstFilesPage, p 0, p 0, i 0x185)'
  ${EndIf}
!macroend

; Reuse the original control rectangles and fonts at any Windows DPI. These
; are native child controls, not an extra page, timer or script callback.
!macro CreateProgressControl Original Class Style Id Result
  System::Call '*(i 0, i 0, i 0, i 0) p.r0'
  System::Call 'user32::GetWindowRect(p ${Original}, p r0)'
  System::Call 'user32::MapWindowPoints(p 0, p $mui.InstFilesPage, p r0, i 2)'
  System::Call '*$0(i.r1, i.r2, i.r3, i.r4)'
  System::Free $0
  IntOp $3 $3 - $1
  IntOp $4 $4 - $2
  System::Call 'user32::CreateWindowExW(i 0, w "${Class}", w "", i ${Style}, i r1, i r2, i r3, i r4, p $mui.InstFilesPage, p ${Id}, p 0, p 0) p.s'
  Pop ${Result}
  SendMessage ${Original} ${WM_GETFONT} 0 0 $5
  SendMessage ${Result} ${WM_SETFONT} $5 1
!macroend

Function ShowInstallProgress
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  StrCpy $InstallProgressBar 0
  StrCpy $InstallProgressText 0
  !insertmacro CreateProgressControl $mui.InstFilesPage.ProgressBar "msctls_progress32" 0x50000001 1204 $InstallProgressBar
  !insertmacro CreateProgressControl $mui.InstFilesPage.Text "STATIC" 0x50000080 1206 $InstallProgressText
  ${If} $InstallProgressBar P<> 0
  ${AndIf} $InstallProgressText P<> 0
    ShowWindow $mui.InstFilesPage.ProgressBar ${SW_HIDE}
    ShowWindow $mui.InstFilesPage.Text ${SW_HIDE}
    ; The themed Windows bar eases toward its target after PBM_SETPOS. Use
    ; immediate smooth filling so the painted length matches the shown number.
    System::Call 'uxtheme::SetWindowTheme(p $InstallProgressBar, w "", w "")'
    SendMessage $InstallProgressBar ${PBM_SETRANGE32} 0 100
    SendMessage $InstallProgressBar ${PBM_SETBARCOLOR} 0 0x385DFF
    SendMessage $InstallProgressBar ${PBM_SETBKCOLOR} 0 0xEAE7E5
    !insertmacro InstallProgress 0 "准备安装"
  ${Else}
    ; If Windows cannot create either child, retain a usable native page
    ; without a second, unrelated percentage in its status text.
    System::Call 'user32::DestroyWindow(p $InstallProgressBar)'
    System::Call 'user32::DestroyWindow(p $InstallProgressText)'
    StrCpy $InstallProgressBar 0
    StrCpy $InstallProgressText 0
    SendMessage $mui.InstFilesPage.Text ${WM_SETTEXT} 0 "STR:正在安装声屿音乐"
  ${EndIf}
  SetDetailsPrint listonly
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "此安装包适用于 64 位 Windows。" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $Previous HKCU "${APP_KEY}" "InstallLocation"
  ; NSIS applies /D before calling .onInit. Keep the explicit directory.
  ${If} $Previous != ""
  ${AndIf} $INSTDIR == "$LOCALAPPDATA\Programs\Shengyu Music"
    StrCpy $INSTDIR $Previous
  ${EndIf}
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NoShortcuts" $1
  ${IfNot} ${Errors}
    StrCpy $NoLinks "yes"
  ${EndIf}
FunctionEnd

Function CheckDirectory
  ; A registered copy may be updated in place. Never orphan it by silently
  ; repointing the uninstall registration at a different directory.
  ${If} $Previous != $INSTDIR
    ${If} $Previous != ""
    ${AndIf} ${FileExists} "$Previous\${UNINSTALLER}"
      MessageBox MB_ICONEXCLAMATION "已有安装位于 $Previous。升级时请使用原目录。如需更改目录，请先卸载旧版。个人曲库和播放记录会保留。" /SD IDOK
      SetErrorLevel 6
      Abort
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\${APP_EXE}"
    ${OrIf} ${FileExists} "$INSTDIR\${UNINSTALLER}"
    ${OrIf} ${FileExists} "$INSTDIR\shengyu.ico"
      MessageBox MB_ICONEXCLAMATION "所选目录含有其他同名文件。请选择独立的安装目录。" /SD IDOK
      SetErrorLevel 4
      Abort
    ${EndIf}
  ${EndIf}
  SetErrorLevel 0
FunctionEnd

; Only migrate or remove links registered by this installation. A shortcut
; with the same name can point to the Electron build or to another program.
Var LinkFile
Var LinkTarget
!macro DefineLinkReader Prefix
Function ${Prefix}ReadLinkTarget
  StrCpy $LinkTarget ""
  IfFileExists "$LinkFile" 0 done
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("$LinkFile",0).r2'
      ${If} $2 = 0
        ${IShellLink::GetPath} $0 '(.r3,${NSIS_MAX_STRLEN},0,0).r2'
        ${If} $2 = 0
          StrCpy $LinkTarget $3
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
  done:
FunctionEnd
!macroend
!insertmacro DefineLinkReader ""
!insertmacro DefineLinkReader "un."

!macro UpgradeShortcut Folder Flag
  ReadRegDWORD $4 HKCU "${APP_KEY}" "${Flag}"
  ${If} $4 = 1
    StrCpy $LinkFile "${Folder}\${LEGACY_SHORTCUT}"
    Call ReadLinkTarget
    ${If} $LinkTarget == "$INSTDIR\${APP_EXE}"
      StrCpy $LinkFile "${Folder}\${SHORTCUT}"
      ${IfNot} ${FileExists} "$LinkFile"
        Rename "${Folder}\${LEGACY_SHORTCUT}" "$LinkFile"
      ${Else}
        Call ReadLinkTarget
        ${If} $LinkTarget == "$INSTDIR\${APP_EXE}"
          Delete "${Folder}\${LEGACY_SHORTCUT}"
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro AddShortcut Folder Flag Percent Status
  ${If} $NoLinks != "yes"
  ${AndIfNot} ${FileExists} "${Folder}\${SHORTCUT}"
    !insertmacro InstallProgress ${Percent} "${Status}"
    ClearErrors
    CreateShortcut "${Folder}\${SHORTCUT}" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\shengyu.ico"
    ${IfNot} ${Errors}
      WriteRegDWORD HKCU "${APP_KEY}" "${Flag}" 1
    ${EndIf}
  ${EndIf}
!macroend

!macro RemoveShortcut Folder Flag
  ReadRegDWORD $4 HKCU "${APP_KEY}" "${Flag}"
  ${If} $4 = 1
    StrCpy $LinkFile "${Folder}\${SHORTCUT}"
    Call un.ReadLinkTarget
    ${If} $LinkTarget == "$INSTDIR\${APP_EXE}"
      Delete "$LinkFile"
    ${EndIf}
    StrCpy $LinkFile "${Folder}\${LEGACY_SHORTCUT}"
    Call un.ReadLinkTarget
    ${If} $LinkTarget == "$INSTDIR\${APP_EXE}"
      Delete "$LinkFile"
    ${EndIf}
  ${EndIf}
!macroend

Section "声屿音乐主程序" Core
  SectionIn RO
  Call CheckDirectory
  !insertmacro InstallProgress 5 "检查安装目录"
  ClearErrors
  SetOutPath "$INSTDIR"
  IfErrors writeFailed
  IfFileExists "$INSTDIR\${APP_EXE}" 0 copyFiles
    ; Windows can briefly retain the image after the player exits. Retry for
    ; up to two seconds, leaving the installed files untouched if still in use.
    StrCpy $1 20
    probe:
      ClearErrors
      FileOpen $0 "$INSTDIR\${APP_EXE}" a
      IfErrors 0 opened
      ${If} $1 = 0
        Goto locked
      ${EndIf}
      IntOp $1 $1 - 1
      Sleep 100
      Goto probe
    opened:
      FileClose $0
  copyFiles:
  !insertmacro InstallProgress 10 "安装主程序"
  ClearErrors
  File "/oname=${APP_EXE}" "${APP_FILE}"
  IfErrors writeFailed
  !insertmacro InstallProgress 75 "安装应用图标"
  ClearErrors
  File /oname=shengyu.ico "..\build\icon.ico"
  IfErrors writeFailed
  !insertmacro InstallProgress 80 "创建卸载程序"
  ClearErrors
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"
  IfErrors writeFailed

  !insertmacro InstallProgress 85 "登记应用信息"
  ClearErrors
  WriteRegStr HKCU "${APP_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${APP_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${APP_KEY}" "Publisher" "${APP_NAME}"
  WriteRegStr HKCU "${APP_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APP_KEY}" "DisplayIcon" "$INSTDIR\shengyu.ico"
  WriteRegStr HKCU "${APP_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}"'
  WriteRegStr HKCU "${APP_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /S'
  WriteRegStr HKCU "${APP_KEY}" "URLInfoAbout" "${LINK}"
  WriteRegDWORD HKCU "${APP_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${APP_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${APP_KEY}" "EstimatedSize" ${SIZE_KB}
  IfErrors writeFailed
  !insertmacro InstallProgress 92 "检查快捷方式"
  ${If} $Previous == $INSTDIR
    !insertmacro UpgradeShortcut "$SMPROGRAMS" "StartLink"
    !insertmacro UpgradeShortcut "$DESKTOP" "DesktopLink"
  ${EndIf}
  Goto done

  locked:
    MessageBox MB_ICONEXCLAMATION "无法更新播放器。请退出正在运行的声屿音乐后再安装。" /SD IDOK
    SetErrorLevel 3
    Abort
  writeFailed:
    MessageBox MB_ICONSTOP "安装失败。请检查磁盘空间和写入权限，选择当前用户可写的目录。" /SD IDOK
    SetErrorLevel 5
    Abort
  done:
SectionEnd

Section "开始菜单快捷方式" StartLink
  !insertmacro AddShortcut "$SMPROGRAMS" "StartLink" 96 "创建开始菜单快捷方式"
SectionEnd

Section "桌面快捷方式" DesktopLink
  !insertmacro AddShortcut "$DESKTOP" "DesktopLink" 98 "创建桌面快捷方式"
SectionEnd

; Always selected, even with /NoShortcuts or both optional sections disabled.
; Any directory, lock or write failure aborts before this successful endpoint.
Section "-完成安装"
  SectionIn RO
  !insertmacro InstallProgress 100 "安装完成"
  ; MUI immediately leaves this page on success. Keep the completed frame
  ; visible briefly, without delaying silent installs or simulating progress.
  ${If} $InstallProgressBar P<> 0
    Sleep 220
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${Core} "安装 Rust 原生播放器。歌曲和个人存档始终独立保存。"
  !insertmacro MUI_DESCRIPTION_TEXT ${StartLink} "从 Windows 开始菜单打开声屿音乐。"
  !insertmacro MUI_DESCRIPTION_TEXT ${DesktopLink} "在当前用户的桌面上创建快捷方式。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  SetRegView 64
  SetShellVarContext current
  ReadRegStr $0 HKCU "${APP_KEY}" "InstallLocation"
  ${If} $0 != $INSTDIR
    MessageBox MB_ICONEXCLAMATION "此目录与已注册的安装位置不符。请从 Windows 设置中的应用列表卸载。" /SD IDOK
    SetErrorLevel 7
    Abort
  ${EndIf}
  ClearErrors
  Delete "$INSTDIR\${APP_EXE}"
  ${If} ${Errors}
    MessageBox MB_ICONEXCLAMATION "请退出播放器后再卸载。" /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}
  !insertmacro RemoveShortcut "$SMPROGRAMS" "StartLink"
  !insertmacro RemoveShortcut "$DESKTOP" "DesktopLink"
  DeleteRegKey HKCU "${APP_KEY}"
  Delete "$INSTDIR\shengyu.ico"
  Delete "$INSTDIR\${UNINSTALLER}"
  ; Remove the directory only if empty. Never touch a music file or profile.
  RMDir "$INSTDIR"
SectionEnd
