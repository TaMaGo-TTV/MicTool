; Installer für MicTool. Bauen: siehe installer\bauen.ps1
#define Exe "..\target\release\mictool.exe"
#define Version GetVersionNumbersString(Exe)
#define Version Copy(Version, 1, RPos(".", Version) - 1)

[Setup]
AppId={{7E3C1B52-4B0F-4E57-9C61-6D2A9F0B7A41}
AppName=MicTool
AppVersion={#Version}
AppPublisher=MicTool
VersionInfoVersion={#Version}
; Nur für den angemeldeten Benutzer: kein Admin nötig
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\MicTool
DisableDirPage=auto
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\target\installer
OutputBaseFilename=MicTool-Setup
SetupIconFile=..\assets\mictool.ico
UninstallDisplayIcon={app}\MicTool.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
de.Autostart=Mit Windows starten (unsichtbar im Infobereich)
en.Autostart=Start with Windows (hidden in the tray)
de.DropSettings=Auch deine MicTool-Einstellungen löschen?
en.DropSettings=Delete your MicTool settings as well?

[Tasks]
Name: "autostart"; Description: "{cm:Autostart}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "MicTool.exe"; Flags: ignoreversion
Source: "..\LIZENZEN-DRITTER.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\MicTool"; Filename: "{app}\MicTool.exe"
Name: "{autodesktop}\MicTool"; Filename: "{app}\MicTool.exe"; Tasks: desktopicon

[Registry]
; Derselbe Eintrag, den auch der Schalter in MicTool setzt
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "MicTool"; ValueData: """{app}\MicTool.exe"" --tray"; Tasks: autostart; Check: not IsUpdate

[Run]
Filename: "{app}\MicTool.exe"; Description: "{cm:LaunchProgram,MicTool}"; Flags: nowait postinstall skipifsilent
; Hat MicTool sich selbst aktualisiert, startet es danach so wieder, wie es vorher lief
Filename: "{app}\MicTool.exe"; Parameters: "{param:UPDATE|}"; Check: IsUpdate; Flags: nowait

[UninstallRun]
; Beendet MicTool und stellt Kabelnamen, Standard-Mikrofon und Autostart zurück
Filename: "{app}\MicTool.exe"; Parameters: "--reset"; Flags: runhidden waituntilterminated; RunOnceId: "Reset"

[Code]
// Von MicTool selbst gestartet (/UPDATE=--tray oder --open). Dann bleibt der Autostart, wie er ist.
function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|}') <> '';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  // Beim Aktualisieren erst die laufende Version beenden
  if FileExists(ExpandConstant('{app}\MicTool.exe')) then
    Exec(ExpandConstant('{app}\MicTool.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if (Step = usPostUninstall) and DirExists(ExpandConstant('{userappdata}\MicTool')) then
    if SuppressibleMsgBox(CustomMessage('DropSettings'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(ExpandConstant('{userappdata}\MicTool'), True, True, True);
end;
