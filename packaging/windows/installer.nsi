Unicode true
RequestExecutionLevel user
!include "LogicLib.nsh"
!include "x64.nsh"

!define TARGET "..\..\apps\desktop\target"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\dev.maltronic.ritmera"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPID "Software\Classes\AppUserModelId\dev.maltronic.ritmera"

Name "Ritmera"
OutFile "${TARGET}\Ritmera-Windows-x64.exe"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Ritmera"
VIAddVersionKey "FileDescription" "Ritmera Installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Maltronic"
SetCompressor /SOLID lzma
AllowSkipFiles off

Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

!macro Prepare options
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "Ritmera requires 64-bit Windows." /SD IDOK
        Abort
    ${EndIf}
    SetShellVarContext current
    SetRegView 64
    ; Keep both operations independent of /D and the uninstaller's location.
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Ritmera"
    InitPluginsDir
    File "/oname=$PLUGINSDIR\prepare.ps1" "prepare.ps1"
    nsExec::ExecToLog '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\prepare.ps1" -Executable "$INSTDIR\ritmera.exe" ${options}'
    Pop $0
    ${If} $0 != 0
        MessageBox MB_ICONSTOP "Could not prepare Ritmera. Close Ritmera and check Windows PowerShell is available." /SD IDOK
        Abort
    ${EndIf}
!macroend

Section "Install"
    !insertmacro Prepare ""
    ClearErrors
    SetOutPath "$INSTDIR"
    File "${TARGET}\release\ritmera.exe"
    File "..\..\LICENSE"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Ritmera.lnk" "$INSTDIR\ritmera.exe"
    WriteRegStr HKCU "${ARP}" "DisplayName" "Ritmera"
    WriteRegStr HKCU "${ARP}" "Publisher" "Maltronic"
    WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\ritmera.exe"
    WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${ARP}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${ARP}" "NoModify" 1
    WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
    IfErrors 0 +2
        Abort "Could not complete the Ritmera installation."
SectionEnd

Section "Uninstall"
    !insertmacro Prepare "-Uninstall"
    ClearErrors
    Delete "$INSTDIR\ritmera.exe"
    IfErrors 0 +2
        Abort "Close Ritmera and retry uninstalling."

    ; Preserve a Run entry pointing at a separate portable copy.
    ReadRegStr $0 HKCU "${RUN}" "Ritmera"
    ${If} $0 == '"$INSTDIR\ritmera.exe" --login'
        DeleteRegValue HKCU "${RUN}" "Ritmera"
        IfErrors 0 +2
            Abort "Could not remove the Ritmera login entry."
    ${ElseIf} $0 != ""
        Goto keepNotifications
    ${EndIf}
    ; The notification key is absent until the first reminder is delivered.
    ClearErrors
    ReadRegStr $0 HKCU "${APPID}" "DisplayName"
    ${IfNot} ${Errors}
        DeleteRegKey HKCU "${APPID}"
        IfErrors 0 +2
            Abort "Could not remove Ritmera notification registration."
    ${EndIf}
    keepNotifications:
    ClearErrors
    Delete "$SMPROGRAMS\Ritmera.lnk"
    Delete "$INSTDIR\LICENSE"
    IfErrors 0 +2
        Abort "Could not remove installed files."
    DeleteRegKey HKCU "${ARP}"
    IfErrors 0 +2
        Abort "Could not remove the Ritmera uninstall entry."
    Delete "$INSTDIR\Uninstall.exe"
    ; Never recurse or touch the sibling dev.maltronic.ritmera profile.
    RMDir "$INSTDIR"
SectionEnd
