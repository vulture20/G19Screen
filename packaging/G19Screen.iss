; SPDX-License-Identifier: AGPL-3.0-or-later
;
; Copyright (C) 2026 G19Screen-Mitwirkende
;
; Inno-Setup-Skript für den G19Screen-Installer. Wird von der CI gebaut:
;   ISCC /DAppVersion=0.7.1 /DSourceDir=..\package /O..\dist G19Screen.iss
;
; Ablauf bei Installation und Update:
;   1. Laufenden Dienst stoppen und austragen (nur bei Update)
;   2. Dateien nach {app} kopieren
;   3. Signaturzertifikat bei „Vertrauenswürdige Stammzertifizierungsstellen“
;      und „Vertrauenswürdige Herausgeber“ eintragen
;   4. WinUSB für die G19 einrichten (optional, ersetzt Zadig)
;   5. Virtuelles Anzeigegerät anlegen bzw. Treiber aktualisieren
;   6. Dienst eintragen und starten

#ifndef AppVersion
  #error AppVersion muss mit /DAppVersion=x.y.z gesetzt werden
#endif
#ifndef SourceDir
  #define SourceDir "..\package"
#endif

#define AppName "G19Screen"
#define AppUrl "https://github.com/vulture20/G19Screen"

[Setup]
AppId={{E58251AA-9665-48CC-80F3-B00A7795028D}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=G19Screen-Mitwirkende
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
LicenseFile={#SourceDir}\LICENSE
OutputBaseFilename=G19Screen-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\g19screen.ico
UninstallDisplayIcon={app}\g19screen.ico
PrivilegesRequired=admin
; Die Claude-Anmeldung liegt im Profil des Benutzers; sie wird beim Deinstallieren entfernt.
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; IddCx 1.4 braucht Windows 10, Version 2004 oder neuer
MinVersion=10.0.19041
UninstallDisplayName={#AppName}
SetupLogging=yes
CloseApplications=yes

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "winusb"; Description: "WinUSB-Treiber für die G19 einrichten (ersetzt die Einrichtung mit Zadig)"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Dirs]
Name: "{commonappdata}\G19Screen"; Permissions: users-modify

[Icons]
Name: "{group}\Nach Updates suchen"; Filename: "{app}\g19screen-setup.exe"; Parameters: "update --pause"; IconFilename: "{app}\g19screen.ico"
Name: "{group}\Anleitung"; Filename: "{app}\README.md"
Name: "{group}\G19Screen-Einstellungen"; Filename: "{app}\g19screen-settings.exe"; IconFilename: "{app}\g19screen.ico"
Name: "{group}\Dienst-Protokoll"; Filename: "{commonappdata}\G19Screen\service.log"
Name: "{group}\G19Screen deinstallieren"; Filename: "{uninstallexe}"

[Registry]
; Tasten-Helfer bei jeder Anmeldung starten
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "G19ScreenAgent"; ValueData: """{app}\g19screen-agent.exe"""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\g19screen-agent.exe"; Flags: nowait runasoriginaluser
Filename: "{app}\g19screen-settings.exe"; Description: "Einstellungen öffnen"; Flags: nowait postinstall skipifsilent runasoriginaluser unchecked

[InstallDelete]
; Mitgelieferte Plugins neu ablegen, damit entfernte Plugins nach einem Update verschwinden.
Type: filesandordirs; Name: "{app}\plugins"

[UninstallDelete]
; Protokoll des Installers; der Programmordner verschwindet danach, wenn er leer ist.
Type: files; Name: "{app}\install.log"
Type: filesandordirs; Name: "{commonappdata}\G19Screen\plugins"
Type: files; Name: "{commonappdata}\G19Screen\claude-nutzung.json"
Type: files; Name: "{localappdata}\G19Screen\claude-anmeldung.json"
Type: dirifempty; Name: "{localappdata}\G19Screen"
Type: dirifempty; Name: "{app}"

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\cleanup.ps1"""; Flags: runhidden waituntilterminated; RunOnceId: "Cleanup"

[Code]
var
  LogFile: String;

{ Führt ein Programm versteckt aus und hängt seine Ausgabe an install.log an. }
function RunTool(const Caption, FileName, Params: String; Critical: Boolean): Boolean;
var
  Code: Integer;
  CmdLine: String;
begin
  WizardForm.StatusLabel.Caption := Caption;
  CmdLine := '/S /C ""' + FileName + '" ' + Params + ' >> "' + LogFile + '" 2>&1"';
  Log('Starte: ' + FileName + ' ' + Params);
  if not Exec(ExpandConstant('{cmd}'), CmdLine, ExpandConstant('{app}'), SW_HIDE,
              ewWaitUntilTerminated, Code) then
    Code := -1;
  Log('Rückgabewert: ' + IntToStr(Code));
  Result := (Code = 0);
  if (not Result) and Critical then
    MsgBox('Dieser Schritt ist fehlgeschlagen:' + #13#10 + Caption + #13#10#13#10 +
           'Einzelheiten stehen in ' + LogFile, mbError, MB_OK);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  OldService: String;
begin
  Result := '';
  { Laufende Programme beenden, sonst sind die EXE-Dateien gesperrt. }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM g19screen-agent.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM g19screen-settings.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  { Plugins laufen als eigene Programme aus dem Unterordner plugins. }
  Exec('powershell.exe', '-NoProfile -ExecutionPolicy Bypass -Command "Get-Process | Where-Object { $_.Path -like ''' +
       ExpandConstant('{app}') + '\plugins\*'' } | Stop-Process -Force"', '', SW_HIDE, ewWaitUntilTerminated, Code);
  { Bei einem Update den alten Dienst anhalten. }
  OldService := ExpandConstant('{app}\g19screen-service.exe');
  if FileExists(OldService) then
    Exec(OldService, 'uninstall-service', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  App, Cert: String;
begin
  if CurStep <> ssPostInstall then
    exit;
  App := ExpandConstant('{app}');
  LogFile := App + '\install.log';
  Cert := App + '\G19Screen.cer';

  RunTool('Zertifikat eintragen …', ExpandConstant('{sys}\certutil.exe'),
          '-addstore -f Root "' + Cert + '"', True);
  RunTool('Zertifikat eintragen …', ExpandConstant('{sys}\certutil.exe'),
          '-addstore -f TrustedPublisher "' + Cert + '"', True);

  if WizardIsTaskSelected('winusb') then
    { Ist die G19 nicht angesteckt, meldet pnputil einen Fehler, legt das
      Treiberpaket aber trotzdem ab. Daher nicht kritisch. }
    RunTool('WinUSB für die G19 einrichten …', ExpandConstant('{sys}\pnputil.exe'),
            '/add-driver "' + App + '\winusb\G19WinUSB.inf" /install', False);

  RunTool('Anzeigetreiber installieren …', App + '\g19screen-setup.exe',
          'install "' + App + '\driver\G19ScreenDriver.inf"', True);
  RunTool('Dienst starten …', App + '\g19screen-service.exe', 'install-service', True);
end;
