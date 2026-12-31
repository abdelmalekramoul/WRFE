; WRFE installer: per user, no administrator rights.
; It copies files and adds shortcuts. Every change to how Windows behaves is made by WRFE-Setup.exe (which saves Windows' settings
; first), and undone by it before any file is removed.
;
; makensis -DBIN=<folder with the files> -DOUTDIR=<folder> wrfe.nsi

Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define VERSION "1.0.0"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\WRFE"
!define RUNONCE "Software\Microsoft\Windows\CurrentVersion\RunOnce"
!define AUMID "WRFE.FileExplorer"
!define REGBACK "$LOCALAPPDATA\WRFE Backup\Put Windows back (double-click).reg"

Name "WRFE"
Caption "WRFE ${VERSION}"
OutFile "${OUTDIR}/WRFE-Install-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\WRFE"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "WRFE"
VIAddVersionKey "FileDescription" "WRFE installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT. Based on rustyfiles, (c) 2026 Ozer Guzel (gelenmedya)"

!define MUI_ICON "${BIN}/wrfe.ico"
!define MUI_UNICON "${BIN}/wrfe.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "$(Welcome)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\WRFE-Setup.exe"
!define MUI_FINISHPAGE_RUN_TEXT "$(OpenSetup)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${BIN}/LICENSE.txt"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Arabic"

LangString Welcome ${LANG_ENGLISH} "WRFE is a file explorer that can also take the place of Windows' Open and Save window.$\r$\n$\r$\nBefore anything in Windows is changed, a copy of the settings is saved, and uninstalling puts them back.$\r$\n$\r$\nIt is installed for your user only, without administrator rights."
LangString Welcome ${LANG_ARABIC} "WRFE مستكشف ملفات يمكنه أيضاً أن يحل محل نافذة الفتح والحفظ الخاصة بويندوز.$\r$\n$\r$\nقبل تغيير أي شيء في ويندوز تُحفظ نسخة من الإعدادات، وإلغاء التثبيت يعيدها كما كانت.$\r$\n$\r$\nيُثبَّت لحسابك فقط، دون صلاحيات المسؤول."
LangString OpenSetup ${LANG_ENGLISH} "Open the setup and test window"
LangString OpenSetup ${LANG_ARABIC} "فتح نافذة الإعداد والاختبار"
LangString Need64 ${LANG_ENGLISH} "WRFE needs 64-bit Windows 10 or Windows 11."
LangString Need64 ${LANG_ARABIC} "يحتاج WRFE إلى ويندوز 10 أو 11 بنواة 64 بت."
LangString StopFailed ${LANG_ENGLISH} "WRFE could not be stopped, so its files were not replaced. Close WRFE and try again."
LangString StopFailed ${LANG_ARABIC} "تعذر إيقاف WRFE فلم تُستبدل ملفاته. أغلق WRFE وحاول مجدداً."
LangString CopyFailed ${LANG_ENGLISH} "The files could not be written. Windows uses its own file window until you install again."
LangString CopyFailed ${LANG_ARABIC} "تعذرت كتابة الملفات. سيستخدم ويندوز نافذته الخاصة إلى أن تعيد التثبيت."
LangString NotSetUp ${LANG_ENGLISH} "WRFE is installed, but Windows was not changed. Open $\"WRFE Setup and test$\" from the Start menu to see why."
LangString NotSetUp ${LANG_ARABIC} "ثُبِّت WRFE لكن لم يتغير شيء في ويندوز. افتح $\"WRFE Setup and test$\" من قائمة ابدأ لمعرفة السبب."
LangString NotRemoved ${LANG_ENGLISH} "Windows could not be put back completely, so nothing was deleted. Open $\"WRFE Setup and test$\", then try again."
LangString NotRemoved ${LANG_ARABIC} "تعذرت استعادة ويندوز بالكامل فلم يُحذف أي ملف. افتح $\"WRFE Setup and test$\" ثم حاول مجدداً."

Var Quiet
Var Cleanup

Function .onInit
  StrCpy $Quiet ""
  StrCpy $Cleanup 0
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "$(Need64)" /SD IDOK
    SetErrorLevel 4
    Abort
  ${EndIf}
  ${If} ${Silent}
    StrCpy $Quiet "--quiet"
  ${EndIf}
FunctionEnd

Function un.onInit
  StrCpy $Quiet ""
  StrCpy $Cleanup 0
  ${If} ${Silent}
    StrCpy $Quiet "--quiet"
  ${EndIf}
FunctionEnd

; A file that a running program holds cannot be deleted or written over, but it can be renamed. The old one goes at the next sign-in.
!macro Away un
Function ${un}Away
  Exch $0
  Push $1
  ${If} ${FileExists} "$INSTDIR\$0"
    ClearErrors
    Delete "$INSTDIR\$0"
    ${If} ${FileExists} "$INSTDIR\$0"
      GetTempFileName $1 "$INSTDIR"
      Delete $1
      Rename "$INSTDIR\$0" "$1.old"
      StrCpy $Cleanup 1
    ${EndIf}
  ${EndIf}
  ClearErrors
  Pop $1
  Pop $0
FunctionEnd
!macroend
!insertmacro Away ""
!insertmacro Away "un."

!macro Put name
  Push "${name}"
  Call Away
  ClearErrors
  File "${BIN}/${name}"
  ${If} ${Errors}
    Call CopyFailedStop
  ${EndIf}
!macroend

!macro Gone name
  Push "${name}"
  Call un.Away
!macroend

Function CopyFailedStop
  MessageBox MB_OK|MB_ICONSTOP "$(CopyFailed)" /SD IDOK
  SetErrorLevel 5
  Abort
FunctionEnd

; The shortcut carries the same identity as WRFE's windows, so that a pinned shortcut and the open window are one taskbar button.
Function ShortcutIdentity
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  Push $7
  System::Call 'ole32::CoCreateInstance(g "{00021401-0000-0000-C000-000000000046}", p 0, i 1, g "{000214F9-0000-0000-C000-000000000046}", *p .r1) i .r2'
  ${If} $2 = 0
    System::Call '$1->0(g "{0000010b-0000-0000-C000-000000000046}", *p .r3) i .r2'
    ${If} $2 = 0
      System::Call '$3->5(w r0, i 2) i .r2'
      ${If} $2 = 0
        System::Call '$1->0(g "{886d8eeb-8cf2-4446-8d02-cdba1dbdcf99}", *p .r4) i .r2'
        ${If} $2 = 0
          System::Call '*(g "{9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}", i 5) p .r5'
          System::Call '*(&w64 "${AUMID}") p .r7'
          System::Call '*(&i2 31, &i2 0, &i2 0, &i2 0, p r7, p 0) p .r6'
          System::Call '$4->6(p r5, p r6) i .r2'
          System::Call '$4->7() i .r2'
          System::Call '$3->6(w r0, i 1) i .r2'
          System::Free $5
          System::Free $6
          System::Free $7
          System::Call '$4->2()'
        ${EndIf}
      ${EndIf}
      System::Call '$3->2()'
    ${EndIf}
    System::Call '$1->2()'
  ${EndIf}
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Section "Install"
  SetOutPath "$INSTDIR"
  ${If} ${FileExists} "$INSTDIR\WRFE-Setup.exe"
    ; an update: every program gets Windows' own window while the files are changed
    ClearErrors
    ExecWait '"$INSTDIR\WRFE-Setup.exe" --before-update $Quiet' $0
    ${IfNot} ${Errors}
    ${AndIf} $0 != 0
      MessageBox MB_OK|MB_ICONSTOP "$(StopFailed)" /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
  ${EndIf}

  !insertmacro Put "WRFE.exe"
  !insertmacro Put "wrfe_dialog.dll"
  !insertmacro Put "wrfe_dialog32.dll"
  !insertmacro Put "WRFE-Setup.exe"
  !insertmacro Put "wrfe-test64.exe"
  !insertmacro Put "wrfe-test32.exe"
  !insertmacro Put "LICENSE.txt"
  !insertmacro Put "THIRD-PARTY-NOTICES.txt"

  ; programs that Windows keeps in a sandbox may read the two DLLs too
  nsExec::Exec '"$SYSDIR\icacls.exe" "$INSTDIR\wrfe_dialog.dll" /grant *S-1-15-2-1:(RX)'
  Pop $0
  nsExec::Exec '"$SYSDIR\icacls.exe" "$INSTDIR\wrfe_dialog32.dll" /grant *S-1-15-2-1:(RX)'
  Pop $0

  ; the way out first, then the changes
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "WRFE (Windows Rusty File Explorer)"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "WRFE"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\WRFE.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" $0

  CreateDirectory "$SMPROGRAMS\WRFE"
  CreateShortcut "$SMPROGRAMS\WRFE\WRFE File Explorer.lnk" "$INSTDIR\WRFE.exe"
  CreateShortcut "$SMPROGRAMS\WRFE\WRFE Setup and test.lnk" "$INSTDIR\WRFE-Setup.exe"
  CreateShortcut "$SMPROGRAMS\WRFE\Uninstall WRFE.lnk" "$INSTDIR\Uninstall.exe"
  Push "$SMPROGRAMS\WRFE\WRFE File Explorer.lnk"
  Call ShortcutIdentity

  ${If} $Cleanup = 1
    WriteRegStr HKCU "${RUNONCE}" "WRFE cleanup" 'cmd.exe /d /c del /f /q "$INSTDIR\*.old"'
  ${EndIf}

  ; saves Windows' settings, switches the file windows on and tries them
  ClearErrors
  ExecWait '"$INSTDIR\WRFE-Setup.exe" --install $Quiet' $0
  ${If} ${Errors}
    StrCpy $0 1
  ${EndIf}
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(NotSetUp)" /SD IDOK
    SetErrorLevel 3
  ${EndIf}
SectionEnd

Section "Uninstall"
  ; Windows first. Files only go when that worked: a registration without its DLL would leave programs with no file window.
  ${If} ${FileExists} "$INSTDIR\WRFE-Setup.exe"
    ClearErrors
    ExecWait '"$INSTDIR\WRFE-Setup.exe" --uninstall $Quiet' $0
    ${If} ${Errors}
      StrCpy $0 1
    ${EndIf}
  ${ElseIf} ${FileExists} "${REGBACK}"
    ; the setup program is gone: the way back that was saved next to the copy of the settings (with the 64-bit reg.exe)
    nsExec::Exec '"$WINDIR\Sysnative\reg.exe" import "${REGBACK}"'
    Pop $0
  ${Else}
    StrCpy $0 0
  ${EndIf}
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "$(NotRemoved)" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}

  !insertmacro Gone "WRFE.exe"
  !insertmacro Gone "wrfe_dialog.dll"
  !insertmacro Gone "wrfe_dialog32.dll"
  !insertmacro Gone "WRFE-Setup.exe"
  !insertmacro Gone "wrfe-test64.exe"
  !insertmacro Gone "wrfe-test32.exe"
  !insertmacro Gone "LICENSE.txt"
  !insertmacro Gone "THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\Uninstall.exe"
  Delete "$INSTDIR\*.old"

  Delete "$SMPROGRAMS\WRFE\WRFE File Explorer.lnk"
  Delete "$SMPROGRAMS\WRFE\WRFE Setup and test.lnk"
  Delete "$SMPROGRAMS\WRFE\Uninstall WRFE.lnk"
  RMDir "$SMPROGRAMS\WRFE"
  DeleteRegKey HKCU "${UNKEY}"

  ${If} $Cleanup = 1
    WriteRegStr HKCU "${RUNONCE}" "WRFE cleanup" 'cmd.exe /d /c del /f /q "$INSTDIR\*.old" & rd "$INSTDIR"'
  ${Else}
    DeleteRegValue HKCU "${RUNONCE}" "WRFE cleanup"
    RMDir "$INSTDIR"
  ${EndIf}
SectionEnd
