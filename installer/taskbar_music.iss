; Build: cargo build --release, then ISCC.exe installer\taskbar_music.iss
#define AppName "Taskbar Music"
#define AppExe "taskbar_music.exe"

[Setup]
AppId=TaskbarMusicWidget
AppName={#AppName}
AppVersion=0.2.0
; Per-user install, so no administrator prompt.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DisableProgramGroupPage=yes
DisableDirPage=yes
ArchitecturesAllowed=x64compatible
OutputDir=..\dist
OutputBaseFilename=TaskbarMusicSetup
UninstallDisplayIcon={app}\{#AppExe}
CloseApplications=no

[Tasks]
Name: startup; Description: "Start {#AppName} when I sign in"

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "{app}\{#AppExe}"; Description: "Start {#AppName}"; Flags: nowait postinstall

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#AppExe}"; Flags: runhidden; RunOnceId: "StopWidget"

[Code]
// A running copy locks the exe, so stop it before copying.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
