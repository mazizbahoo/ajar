; What Ajar itself wrote down on this computer, and what its helper keeps open.

!macro StopHelper
  nsis_tauri_utils::KillProcessCurrentUser "ajar-dictation.exe"
  Pop $R0
!macroend

; A scheme goes only when it opens this very copy. ajar:// is ours, the others are borrowed for extensions.
!macro ForgetLinks SCHEME
  ReadRegStr $R0 HKCU "Software\Classes\${SCHEME}\shell\open\command" ""
  ${If} $R0 == '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
    DeleteRegKey HKCU "Software\Classes\${SCHEME}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro StopHelper
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $DeleteAppDataCheckboxState = 1
    ; Kept for the end: until then the removal can still be called off.
    InitPluginsDir
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$PLUGINSDIR\forget.exe"
  ${EndIf}
  !insertmacro StopHelper
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro ForgetLinks "ajar"
    !insertmacro ForgetLinks "raycast"
    !insertmacro ForgetLinks "com.raycast"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "${PRODUCTNAME}"
    ; An update may have brought files that this uninstaller has never heard of. It wrote them down.
    ClearErrors
    FileOpen $R1 "$INSTDIR\.ajar-files" r
    ${IfNot} ${Errors}
      ${Do}
        ClearErrors
        FileRead $R1 $R2
        ${If} ${Errors}
          ${ExitDo}
        ${EndIf}
        ; Without the end of its line.
        StrCpy $R2 $R2 -2
        ${If} $R2 != ""
          Delete "$INSTDIR\$R2"
        ${EndIf}
      ${Loop}
      FileClose $R1
      Delete "$INSTDIR\.ajar-files"
    ${EndIf}
    Delete "$INSTDIR\*.old"
    Delete "$INSTDIR\*.new"
    RMDir "$INSTDIR"
    ${If} $DeleteAppDataCheckboxState = 1
      ExecWait '"$PLUGINSDIR\forget.exe" --forget-secrets'
      SetShellVarContext current
      RMDir /r "$APPDATA\${PRODUCTNAME}"
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}"
    ${EndIf}
  ${EndIf}
!macroend
