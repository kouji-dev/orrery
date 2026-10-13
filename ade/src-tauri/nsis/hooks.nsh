; NSIS installer hooks (bundle.windows.nsis.installerHooks in tauri.conf.json).
;
; 0.25.0 renamed the app binary from `Orrery.exe` to `orrery-ade.exe` so it no
; longer shares an image name with the harness CLI `orrery.exe`. tauri's own
; template deletes the old binary and retargets the shortcuts only when the
; uninstall key records `MainBinaryName`; an install that lacks it (an older
; installer, or one that came from the MSI) would keep a stale `Orrery.exe`
; beside the new one, and its shortcuts would still open it. This runs after
; the files are written and before the installer (or the updater stub) starts
; the app, so the stale binary is gone by the time anything launches.
;
; The product name, the install folder (%LOCALAPPDATA%\Programs\Orrery) and
; the identifier do not change. Never delete anything but the old app binary
; here: the harness CLI is installed elsewhere (`~\.orrery\bin`), never in this
; folder.

!macro ORRERY_RETARGET_SHORTCUT LNK
  ${If} ${FileExists} "${LNK}"
    !insertmacro IsShortcutTarget "${LNK}" "$INSTDIR\Orrery.exe"
    Pop $0
    ${If} $0 = 1
      !insertmacro SetShortcutTarget "${LNK}" "$INSTDIR\${MAINBINARYNAME}.exe"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !if "${MAINBINARYNAME}" != "Orrery"
    ${If} ${FileExists} "$INSTDIR\Orrery.exe"
      Delete "$INSTDIR\Orrery.exe"
    ${EndIf}
    !insertmacro ORRERY_RETARGET_SHORTCUT "$DESKTOP\${PRODUCTNAME}.lnk"
    !insertmacro ORRERY_RETARGET_SHORTCUT "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    !insertmacro ORRERY_RETARGET_SHORTCUT "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  !endif
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; An uninstall removes what the current installer wrote; a stale binary left
  ; by an update across the rename goes too (not during an update, which
  ; reinstalls right after).
  !if "${MAINBINARYNAME}" != "Orrery"
    ${If} $UpdateMode <> 1
      Delete "$INSTDIR\Orrery.exe"
    ${EndIf}
  !endif
!macroend
