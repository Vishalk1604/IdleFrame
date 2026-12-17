; Windows installer for IdleFrame (Inno Setup 6).
;
;   cargo build --release
;   iscc /DAppVersion=0.8.1 installer\idleframe.iss
;
; Writes dist\IdleFrame-Setup.exe. It installs for the current user only (no
; administrator prompt) into %LOCALAPPDATA%\Programs\IdleFrame, adds IdleFrame
; to the Start menu and to Settings > Apps > Installed apps with an
; uninstaller, and can start it with Windows. Settings, saved display modes
; and card pictures in %APPDATA%\IdleFrame are kept on uninstall.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F2C7C1E-4C8B-4E36-9B1A-2D5E8F0A7C31}
AppName=IdleFrame
AppVersion={#AppVersion}
AppVerName=IdleFrame {#AppVersion}
AppPublisher=Vishalk1604
AppPublisherURL=https://github.com/Vishalk1604/IdleFrame
AppSupportURL=https://github.com/Vishalk1604/IdleFrame/issues
AppUpdatesURL=https://github.com/Vishalk1604/IdleFrame/releases
AppComments=Live wallpaper with a clock and PC stats
VersionInfoVersion={#AppVersion}
VersionInfoProductName=IdleFrame
VersionInfoDescription=IdleFrame setup
DefaultDirName={localappdata}\Programs\IdleFrame
DisableDirPage=auto
DefaultGroupName=IdleFrame
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=IdleFrame-Setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\IdleFrame.exe
UninstallDisplayName=IdleFrame
LicenseFile=..\LICENSE
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; close a running IdleFrame before replacing it
CloseApplications=force
RestartApplications=no

[Tasks]
Name: "autostart"; Description: "Start IdleFrame when I sign in to Windows"
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\idleframe.exe"; DestDir: "{app}"; DestName: "IdleFrame.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\IdleFrame"; Filename: "{app}\IdleFrame.exe"; Comment: "Live wallpaper with a clock and PC stats"
Name: "{autoprograms}\IdleFrame Settings"; Filename: "{app}\IdleFrame.exe"; Parameters: "--settings"; Comment: "Themes, widgets and display modes"
Name: "{autodesktop}\IdleFrame"; Filename: "{app}\IdleFrame.exe"; Tasks: desktopicon

[Registry]
; the same entry IdleFrame's own "Start with Windows" switch uses
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "IdleFrame"; ValueData: """{app}\IdleFrame.exe"""; Tasks: autostart

[Run]
Filename: "{app}\IdleFrame.exe"; Description: "Start IdleFrame now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM IdleFrame.exe /F"; Flags: runhidden; RunOnceId: "StopIdleFrame"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  { stop a running copy (also one started from elsewhere) so it can be replaced }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM IdleFrame.exe /F', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  { unticked "start with Windows": take out an entry left from before }
  if (CurStep = ssPostInstall) and not WizardIsTaskSelected('autostart') then
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'IdleFrame');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'IdleFrame');
end;
