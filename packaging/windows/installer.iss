; ============================================================================
; Inno Setup 7 Template (HeroZaGa Studios / InnoWizard)
; Incluye:
; - Soporte Multi-Arch (x64, x86, arm64) y UniversalMode=1
; - 6 idiomas con dialogos Update / Reinstall / Downgrade
; - Desinstalador localizado ("Desinstalar <App>.exe" / "Uninstall <App>.exe")
; - Archivo .dat oculto (HIDDEN | SYSTEM)
; - Imagenes HiDPI del asistente (`assets/inno/`, plantillas en `images/inno/`)
; - Icono de instalador (`assets/icons/setup/setup.ico` -> fallback `assets/icons/app/app.ico`)
; ============================================================================

#ifndef AppVersion
  #define AppVersion "0.15.0"
#endif
#ifndef Arch
  #define Arch "x64"
#endif
#ifndef UniversalMode
  #define UniversalMode "0"
#endif
#ifndef InstalledBy
  #define InstalledBy "Standalone"
#endif
#ifndef WinFspMsi
  #define WinFspMsi ""
#endif

; --- Personaliza estos valores para tu proyecto ---
#define MyAppGuid "{B2590DF1-4F02-48FD-8A47-CE312135A8E7}"
#define MyAppId "{" + MyAppGuid
#define MyAppName "SharedxAI"
#define MyPublisher "HeroZaGa Studios"
#define MyDefaultDir "{autopf}\SharedxAI"
#define MyMainExe "sharedxai.exe"
#define MyRegSubkey "Software\HeroZaGa Studios\SharedxAI"

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppVerName={#MyAppName} {#AppVersion}
AppPublisher={#MyPublisher}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}
VersionInfoCompany={#MyPublisher}
VersionInfoDescription={#MyAppName} Setup
DefaultDirName={#MyDefaultDir}
DefaultGroupName={#MyAppName}
UsePreviousAppDir=yes
DisableDirPage=auto
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=admin
#if UniversalMode == "1"
ArchitecturesAllowed=x64compatible x86 arm64
ArchitecturesInstallIn64BitMode=x64compatible arm64
#elif Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#elif Arch == "x86"
ArchitecturesAllowed=x86os
ArchitecturesInstallIn64BitMode=
#else
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64compatible
#endif
WizardStyle=modern dynamic
WizardResizable=no

; --- Imagenes del asistente InnoWizard (480x918 banner + 300x300 small) ---
#if FileExists("..\..\assets\inno\WizardImageFile.png")
WizardImageFile=..\..\assets\inno\WizardImageFile.png
#endif
#if FileExists("..\..\assets\inno\WizardImageFileDynamicDark.png")
WizardImageFileDynamicDark=..\..\assets\inno\WizardImageFileDynamicDark.png
#elif FileExists("..\..\assets\inno\WizardImageFile.png")
WizardImageFileDynamicDark=..\..\assets\inno\WizardImageFile.png
#endif
#if FileExists("..\..\assets\inno\WizardSmallImageFile.png")
WizardSmallImageFile=..\..\assets\inno\WizardSmallImageFile.png
#endif
#if FileExists("..\..\assets\inno\WizardSmallImageFileDynamicDark.png")
WizardSmallImageFileDynamicDark=..\..\assets\inno\WizardSmallImageFileDynamicDark.png
#elif FileExists("..\..\assets\inno\WizardSmallImageFile.png")
WizardSmallImageFileDynamicDark=..\..\assets\inno\WizardSmallImageFile.png
#endif

Compression=lzma2/ultra64
SolidCompression=yes

; --- Icono del instalador (estandar: assets/icons/setup/setup.ico -> fallback app/app.ico) ---
#ifdef SetupIcon
  #if SetupIcon != ""
SetupIconFile={#SetupIcon}
  #endif
#elif FileExists("..\..\assets\icons\setup\setup.ico")
SetupIconFile=..\..\assets\icons\setup\setup.ico
#elif FileExists("..\..\assets\icons\app\app.ico")
SetupIconFile=..\..\assets\icons\app\app.ico
#endif

Uninstallable=yes
UninstallDisplayIcon={app}\{#MyMainExe},1
UninstallDisplayName={#MyAppName}
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
ShowLanguageDialog=yes
UsePreviousLanguage=yes
CloseApplications=yes
CloseApplicationsFilter={#MyMainExe}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "portuguese"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
english.UpdatePrompt=An older version (%1 v%2) is already installed.%nDo you want to update to version %3?
spanish.UpdatePrompt=Ya hay una versión anterior instalada (%1 v%2).%n¿Deseas actualizar a la versión %3?
german.UpdatePrompt=Eine ältere Version (%1 v%2) ist bereits installiert.%nMöchten Sie auf Version %3 aktualisieren?
french.UpdatePrompt=Une version antérieure (%1 v%2) est déjà installée.%nVoulez-vous mettre à jour vers la version %3 ?
portuguese.UpdatePrompt=Já existe uma versão anterior instalada (%1 v%2).%nPretende atualizar para a versão %3?
brazilianportuguese.UpdatePrompt=Já há uma versão anterior instalada (%1 v%2).%nDeseja atualizar para a versão %3?

english.ReinstallPrompt=%1 v%2 is already installed on this PC.%nDo you want to reinstall or repair the current installation?
spanish.ReinstallPrompt=%1 v%2 ya está instalado en este equipo.%n¿Deseas reinstalar o reparar la instalación actual?
german.ReinstallPrompt=%1 v%2 ist bereits auf diesem PC installiert.%nMöchten Sie die aktuelle Installation neu installieren oder reparieren?
french.ReinstallPrompt=%1 v%2 est déjà installé sur cet ordinateur.%nVoulez-vous réinstaller ou réparer l'installation actuelle ?
portuguese.ReinstallPrompt=%1 v%2 já está instalado neste computador.%nPretende reinstalar ou reparar a instalação atual?
brazilianportuguese.ReinstallPrompt=%1 v%2 já está instalado neste computador.%nDeseja reinstalar ou reparar a instalação atual?

english.DowngradePrompt=A newer version (%1 v%2) is already installed.%nDo you want to continue anyway with version %3?
spanish.DowngradePrompt=Ya tienes instalada una versión más reciente (%1 v%2).%n¿Deseas continuar de todas formas con la versión %3?
german.DowngradePrompt=Eine neuere Version (%1 v%2) ist bereits installiert.%nMöchten Sie trotzdem mit Version %3 fortfahren?
french.DowngradePrompt=Une version plus récente (%1 v%2) est déjà installée.%nVoulez-vous tout de même continuer avec la version %3 ?
portuguese.DowngradePrompt=Já está instalada uma versão mais recente (%1 v%2).%nPretende continuar mesmo assim com a versão %3?
brazilianportuguese.DowngradePrompt=Já há uma versão mais recente instalada (%1 v%2).%nDeseja continuar mesmo assim com a versão %3?

english.UninstallExePrefix=Uninstall
spanish.UninstallExePrefix=Desinstalar
german.UninstallExePrefix=Deinstallieren
french.UninstallExePrefix=Désinstaller
portuguese.UninstallExePrefix=Desinstalar
brazilianportuguese.UninstallExePrefix=Desinstalar

english.InstallingWinFsp=Installing WinFsp virtual drive driver...
spanish.InstallingWinFsp=Instalando controlador de disco virtual WinFsp...
german.InstallingWinFsp=Installiere WinFsp-Treiber für virtuelle Laufwerke...
french.InstallingWinFsp=Installation du pilote de disque virtuel WinFsp...
portuguese.InstallingWinFsp=A instalar o controlador de disco virtual WinFsp...
brazilianportuguese.InstallingWinFsp=Instalando o driver de disco virtual WinFsp...

[Files]
#if UniversalMode == "1"
Source: "{#PayloadExeArm64}"; DestDir: "{app}"; DestName: "{#MyMainExe}"; Check: IsArm64; Flags: ignoreversion
Source: "{#PayloadExeX64}"; DestDir: "{app}"; DestName: "{#MyMainExe}"; Check: IsX64Compatible and not IsArm64; Flags: ignoreversion
Source: "{#PayloadExeX86}"; DestDir: "{app}"; DestName: "{#MyMainExe}"; Check: not IsX64Compatible; Flags: ignoreversion
#else
Source: "{#PayloadExe}"; DestDir: "{app}"; DestName: "{#MyMainExe}"; Flags: ignoreversion
#endif
#if WinFspMsi != ""
Source: "{#WinFspMsi}"; DestDir: "{tmp}"; DestName: "winfsp.msi"; Check: NeedsWinFsp; Flags: deleteafterinstall
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Icons]
Name: "{autoprograms}\{#MyAppName}\{#MyAppName}"; Filename: "{app}\{#MyMainExe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyMainExe}"; Tasks: desktopicon

[Run]
#if WinFspMsi != ""
Filename: "msiexec.exe"; Parameters: "/i ""{tmp}\winfsp.msi"" /qn /norestart ADDLOCAL=Core"; StatusMsg: "{cm:InstallingWinFsp}"; Check: NeedsWinFsp; Flags: runhidden waituntilterminated
#endif
Filename: "{app}\{#MyMainExe}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKA; Subkey: "{#MyRegSubkey}"; ValueType: string; ValueName: "InstalledBy"; ValueData: "{#InstalledBy}"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#MyRegSubkey}"; ValueType: string; ValueName: "Version"; ValueData: "{#AppVersion}"

[Code]
#ifdef UNICODE
  #define AW "W"
#else
  #define AW "A"
#endif

function SetFileAttributes(lpFileName: string; dwFileAttributes: DWORD): BOOL;
  external 'SetFileAttributes{#AW}@kernel32.dll stdcall';

function NeedsWinFsp: Boolean;
var
  InstallDir: string;
begin
  Result := True;
  if RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\WinFsp', 'InstallDir', InstallDir) or
     RegQueryStringValue(HKLM, 'SOFTWARE\WinFsp', 'InstallDir', InstallDir) then
  begin
    if (InstallDir <> '') and
       (FileExists(AddBackslash(InstallDir) + 'bin\winfsp-x64.dll') or
        FileExists(AddBackslash(InstallDir) + 'bin\winfsp-x86.dll') or
        FileExists(AddBackslash(InstallDir) + 'bin\winfsp-a64.dll')) then
      Result := False;
  end;
end;

procedure RunHiddenCmd(const FileName, Params: string);
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant(FileName), Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure StopRunningTargets;
begin
  RunHiddenCmd('{sys}\taskkill.exe', '/IM {#MyMainExe} /F');
  Sleep(250);
end;

function CompareVersions(const V1, V2: string): Integer;
var
  A, B: string;
  P, N1, N2: Integer;
begin
  A := V1;
  B := V2;
  Result := 0;
  while (Result = 0) and ((A <> '') or (B <> '')) do
  begin
    P := Pos('.', A);
    if P > 0 then begin
      N1 := StrToIntDef(Copy(A, 1, P - 1), 0);
      Delete(A, 1, P);
    end else begin
      N1 := StrToIntDef(A, 0);
      A := '';
    end;

    P := Pos('.', B);
    if P > 0 then begin
      N2 := StrToIntDef(Copy(B, 1, P - 1), 0);
      Delete(B, 1, P);
    end else begin
      N2 := StrToIntDef(B, 0);
      B := '';
    end;

    if N1 < N2 then Result := -1
    else if N1 > N2 then Result := 1;
  end;
end;

function InitializeSetup(): Boolean;
var
  SubKey, InstalledVer, Msg: string;
  Cmp, Resp: Integer;
begin
  Result := True;
  if WizardSilent() then Exit;

  SubKey := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#MyAppGuid}_is1';
  InstalledVer := '';
  if not RegQueryStringValue(HKCU, SubKey, 'DisplayVersion', InstalledVer) then
  begin
    if not RegQueryStringValue(HKLM, SubKey, 'DisplayVersion', InstalledVer) then
      InstalledVer := '';
  end;
  if InstalledVer = '' then Exit;

  Cmp := CompareVersions(InstalledVer, '{#AppVersion}');
  if Cmp < 0 then
  begin
    Msg := FmtMessage(CustomMessage('UpdatePrompt'), ['{#MyAppName}', InstalledVer, '{#AppVersion}']);
    Resp := MsgBox(Msg, mbConfirmation, MB_YESNO);
    if Resp <> IDYES then Result := False;
  end
  else if Cmp = 0 then
  begin
    Msg := FmtMessage(CustomMessage('ReinstallPrompt'), ['{#MyAppName}', '{#AppVersion}']);
    Resp := MsgBox(Msg, mbConfirmation, MB_YESNO or MB_DEFBUTTON2);
    if Resp <> IDYES then Result := False;
  end
  else
  begin
    Msg := FmtMessage(CustomMessage('DowngradePrompt'), ['{#MyAppName}', InstalledVer, '{#AppVersion}']);
    Resp := MsgBox(Msg, mbError, MB_YESNO or MB_DEFBUTTON2);
    if Resp <> IDYES then Result := False;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  OldExe, NewExe, OldDat, NewDat, OldMsg, NewMsg, RegKey, UninstName: String;
begin
  if CurStep = ssInstall then
  begin
    StopRunningTargets;
  end
  else if CurStep = ssPostInstall then
  begin
    UninstName := CustomMessage('UninstallExePrefix') + ' {#MyAppName}';

    OldExe := ExpandConstant('{app}\unins000.exe');
    NewExe := ExpandConstant('{app}\') + UninstName + '.exe';
    OldDat := ExpandConstant('{app}\unins000.dat');
    NewDat := ExpandConstant('{app}\') + UninstName + '.dat';
    OldMsg := ExpandConstant('{app}\unins000.msg');
    NewMsg := ExpandConstant('{app}\') + UninstName + '.msg';

    if FileExists(OldExe) and FileExists(OldDat) then
    begin
      if FileExists(NewExe) then DeleteFile(NewExe);
      if FileExists(NewDat) then DeleteFile(NewDat);
      if FileExists(NewMsg) then DeleteFile(NewMsg);

      if RenameFile(OldExe, NewExe) and RenameFile(OldDat, NewDat) then
      begin
        // $2 = FILE_ATTRIBUTE_HIDDEN | $4 = FILE_ATTRIBUTE_SYSTEM
        SetFileAttributes(NewDat, $2 or $4);

        if FileExists(OldMsg) and RenameFile(OldMsg, NewMsg) then
        begin
          SetFileAttributes(NewMsg, $2 or $4);
        end;

        RegKey := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#MyAppGuid}_is1';
        RegWriteStringValue(HKA, RegKey, 'UninstallString', '"' + NewExe + '"');
        RegWriteStringValue(HKA, RegKey, 'QuietUninstallString', '"' + NewExe + '" /SILENT');
      end;
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopRunningTargets;
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\*\shell\SharedxAISyncPin');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\*\shell\SharedxAISyncUnpin');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\Directory\shell\SharedxAISyncPin');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\Directory\shell\SharedxAISyncUnpin');
  end;
end;
