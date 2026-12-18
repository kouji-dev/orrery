; The Orrery desktop app's installer for Windows (decision 0163 §6): per-user, no
; administrator, into the old ADE's folder, so an installed old ADE updates into
; this app with no step by hand. Built by scripts/release/desktop-package.mjs:
;
;   makensis /DVERSION=0.30.0 /DSTAGE=<folder with orrery-desktop.exe and orrery.exe> /DOUTFILE=<setup.exe> installer.nsi
;
; Switches (every updater that runs it, old and new):
;   /S                       silent (NSIS); a silent install starts the app when done
;   /P                       passive (Tauri's updater): taken as /S
;   /R                       an update (Tauri's updater, ours): taken as /S, so it runs unseen between the app
;                            quitting and opening again, whatever version of the app asked
;   /UPDATE /ARGS ...        Tauri's updater: accepted, ignored
;   /ORRERY_STUB_RELAUNCHES  the old ADE's update window: accepted; it relaunches orrery-ade.exe, which is gone,
;                            so this installer starts the app itself
;   /NS                      no shortcuts
;   /FILESONLY               the files and the uninstaller into the folder, nothing else: no old package removed,
;                            no registry key, no shortcut, the app not started. To check a build beside an
;                            installed Orrery (with /S and /D=<a new folder>); its uninstaller removes its files only
;   /D=<folder>              the install folder (NSIS; last on the line)
;
; The uninstaller takes away the shortcuts and the Apps entry only when they are this folder's: uninstalling a second
; copy never unlists the first.
;
; Limits: an old per-machine install (Program Files) is not removed (it needs an
; administrator); a running agents' node (orrery.exe) is moved aside, never
; stopped, and its old copy is deleted by the next install.

Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!ifndef VERSION
  !error "pass /DVERSION=<x.y.z>"
!endif
!ifndef STAGE
  !error "pass /DSTAGE=<the folder holding orrery-desktop.exe and orrery.exe>"
!endif
!ifndef OUTFILE
  !define OUTFILE "Orrery_${VERSION}_x64-setup.exe"
!endif

!define PRODUCT "Orrery"
!define EXE "orrery-desktop.exe"
!define DEFAULTDIR "$LOCALAPPDATA\Programs\${PRODUCT}"
; The old ADE's: Tauri's NSIS uninstall key, the MSI's folder record and its upgrade code.
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}"
!define OLDKEY "Software\kouji\${PRODUCT}"
!define UPGRADECODE "{CB7D1311-3BE0-4D98-A8BA-AE4FB08907FC}"
; Written into every folder this installer filled: only such a folder's `extensions` is ever deleted.
!define MARKER "orrery.installed"

Name "${PRODUCT}"
OutFile "${OUTFILE}"
InstallDir "${DEFAULTDIR}"
InstallDirRegKey HKCU "${UNINSTKEY}" "InstallLocation"
BrandingText "${PRODUCT} ${VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define MUI_ICON "${__FILEDIR__}\orrery.ico"
!define MUI_UNICON "${__FILEDIR__}\orrery.ico"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Open Orrery"
!define MUI_FINISHPAGE_RUN_FUNCTION Launch
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Add a shortcut to the desktop"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopShortcut

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Var NoShortcuts
Var HadDesktop
Var FilesOnly
Var Ours

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/P" $0
  ${IfNot} ${Errors}
    SetSilent silent
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/NS" $0
  ${IfNot} ${Errors}
    StrCpy $NoShortcuts 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/FILESONLY" $0
  ${IfNot} ${Errors}
    StrCpy $FilesOnly 1
    StrCpy $NoShortcuts 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/R" $0
  ${IfNot} ${Errors}
    SetSilent silent
  ${EndIf}
  ; An install the old ADE's MSI made has no uninstall key of ours: keep the folder it recorded.
  ReadRegStr $0 HKCU "${UNINSTKEY}" "InstallLocation"
  ReadRegStr $1 HKCU "${OLDKEY}" "InstallDir"
  ${If} $0 == ""
  ${AndIf} $1 != ""
  ${AndIf} $INSTDIR == "${DEFAULTDIR}"
    StrCpy $INSTDIR $1
  ${EndIf}
  StrCpy $0 $INSTDIR 1 -1
  ${If} $0 == "\"
    StrCpy $INSTDIR $INSTDIR -1
  ${EndIf}
FunctionEnd

; Windows lets a running exe be renamed, never replaced: the app still quitting and the agents' node are moved aside.
!macro ASIDE NAME
  ${If} ${FileExists} "$INSTDIR\${NAME}"
    ClearErrors
    Delete "$INSTDIR\${NAME}"
    ${If} ${Errors}
      System::Call "kernel32::GetTickCount() i .r9"
      Rename "$INSTDIR\${NAME}" "$INSTDIR\${NAME}.$9.old"
    ${EndIf}
  ${EndIf}
!macroend

; Is $INSTDIR a folder Orrery was installed in: its marker, the app, or the old ADE's app? Into $Ours (1 or empty).
; Any other folder the person picked keeps what it held: its `extensions` is written into, never deleted.
!macro OURS
  StrCpy $Ours ""
  ${If} ${FileExists} "$INSTDIR\${MARKER}"
  ${OrIf} ${FileExists} "$INSTDIR\${EXE}"
  ${OrIf} ${FileExists} "$INSTDIR\orrery-ade.exe"
    StrCpy $Ours 1
  ${EndIf}
!macroend

; A shortcut named Orrery in these places is the old ADE's or ours: it opens this app now.
!macro RETARGET LNK
  ${If} ${FileExists} "${LNK}"
    CreateShortCut "${LNK}" "$INSTDIR\${EXE}" "" "$INSTDIR\orrery.ico"
  ${EndIf}
!macroend

Section "Install"
  ${If} ${FileExists} "$DESKTOP\${PRODUCT}.lnk"
    StrCpy $HadDesktop 1
  ${EndIf}
  ${If} $FilesOnly != 1
    Call RemoveOldMsi
  ${EndIf}

  ; Before anything is moved or copied: the app's own exe is gone once it is set aside.
  !insertmacro OURS
  SetOutPath "$INSTDIR"
  Delete "$INSTDIR\*.old"
  !insertmacro ASIDE "${EXE}"
  ; Also the old app's `Orrery.exe`: one file with the harness's `orrery.exe` on this disk, which replaces it.
  !insertmacro ASIDE "orrery.exe"
  File "/oname=${EXE}" "${STAGE}\orrery-desktop.exe"
  File "/oname=orrery.exe" "${STAGE}\orrery.exe"
  ; Orrery's own extensions beside orrery.exe (launchers, Performance): replaced whole, so none is left over, in a
  ; folder Orrery was installed in only.
  ${If} $Ours == 1
    RMDir /r "$INSTDIR\extensions"
  ${EndIf}
  SetOutPath "$INSTDIR\extensions"
  File /r "${STAGE}\extensions\*.*"
  SetOutPath "$INSTDIR"
  File "/oname=orrery.ico" "${__FILEDIR__}\orrery.ico"
  ; The licences of the fonts built into the app (SIL OFL 1.1 asks that they travel with it).
  File "/oname=THIRD-PARTY-FONTS.md" "${__FILEDIR__}\..\THIRD-PARTY-FONTS.md"
  ; The old ADE's app binary (0.25.0 and later).
  !insertmacro ASIDE "orrery-ade.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  FileOpen $0 "$INSTDIR\${MARKER}" w
  FileWrite $0 "${VERSION}"
  FileClose $0

  ${If} $FilesOnly != 1
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\orrery.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "kouji"
  WriteRegStr HKCU "${UNINSTKEY}" "URLInfoAbout" "https://getorrery.dev"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
  ${EndIf}

  ${If} $NoShortcuts != 1
    ; The shortcuts start in the person's folder: the app's agents start where it starts.
    SetOutPath "$PROFILE"
    CreateShortCut "$SMPROGRAMS\${PRODUCT}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\orrery.ico"
    !insertmacro RETARGET "$SMPROGRAMS\${PRODUCT}\${PRODUCT}.lnk"
    ${If} $HadDesktop == 1
      CreateShortCut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\orrery.ico"
    ${EndIf}
  ${EndIf}

  ${If} $FilesOnly != 1
    ${If} ${Silent}
      Call Launch
    ${EndIf}
  ${EndIf}
SectionEnd

; The old ADE's per-user MSI, when this machine has one: removed first, so one Orrery is listed in Apps.
; A per-machine one needs an administrator: msiexec then changes nothing and it stays.
Function RemoveOldMsi
  System::Call 'msi::MsiEnumRelatedProductsW(w "${UPGRADECODE}", i 0, i 0, w .r1) i .r0'
  ${If} $0 == 0
    ExecWait '"$SYSDIR\msiexec.exe" /x $1 /qn REBOOT=ReallySuppress' $2
    DetailPrint "The old Orrery package $1: msiexec exited $2"
  ${EndIf}
FunctionEnd

Function Launch
  SetOutPath "$PROFILE"
  Exec '"$INSTDIR\${EXE}"'
FunctionEnd

Function DesktopShortcut
  SetOutPath "$PROFILE"
  CreateShortCut "$DESKTOP\${PRODUCT}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\orrery.ico"
FunctionEnd

Function un.onInit
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}" a
    ${If} ${Errors}
      MessageBox MB_ICONEXCLAMATION "Orrery is open. Quit it, then run the uninstaller again." /SD IDOK
      Abort
    ${EndIf}
    FileClose $0
  ${EndIf}
FunctionEnd

Section "Uninstall"
  !insertmacro OURS
  Delete "$INSTDIR\${EXE}"
  ; The agents' node may still run: moved aside, it goes with the folder's next clean-up.
  !insertmacro ASIDE "orrery.exe"
  Delete "$INSTDIR\*.old"
  Delete "$INSTDIR\orrery.ico"
  Delete "$INSTDIR\THIRD-PARTY-FONTS.md"
  ${If} $Ours == 1
    RMDir /r "$INSTDIR\extensions"
  ${EndIf}
  Delete "$INSTDIR\${MARKER}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  ; Only this install's: the Apps entry names its folder. Another copy's shortcuts and entry stay.
  ReadRegStr $0 HKCU "${UNINSTKEY}" "InstallLocation"
  ${If} $0 == $INSTDIR
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
    Delete "$DESKTOP\${PRODUCT}.lnk"
    DeleteRegKey HKCU "${UNINSTKEY}"
    DeleteRegKey HKCU "${OLDKEY}"
  ${EndIf}
SectionEnd
