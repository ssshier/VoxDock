#ifndef AppVersion
  #error AppVersion must be supplied by xtask or build-windows.ps1
#endif
#ifndef AppArch
  #define AppArch "x64"
#endif
#ifndef InstallerSuffix
  #define InstallerSuffix ""
#endif
#ifndef AppExe
  #error AppExe must be supplied by xtask or build-windows.ps1
#endif
#ifndef WorkerExe
  #error WorkerExe must be supplied by xtask or build-windows.ps1
#endif
#ifndef OutputDir
  #error OutputDir must be supplied by xtask or build-windows.ps1
#endif

[Setup]
AppId={{8F4E2C1A-6B3D-4E91-9A72-5C1D8E3F4A20}
AppName=VoxDock
AppVersion={#AppVersion}
AppPublisher=VoxDock
VersionInfoVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\VoxDock
DefaultGroupName=VoxDock
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=VoxDock-{#AppVersion}-windows-{#AppArch}{#InstallerSuffix}-setup
SetupIconFile=..\assets\icons\voxdock.ico
UninstallDisplayIcon={app}\voxdock.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked
Name: "autostart"; Description: "Launch VoxDock automatically at sign-in"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "voxdock.exe"; Flags: ignoreversion
Source: "{#WorkerExe}"; DestDir: "{app}"; DestName: "vox-worker.exe"; Flags: ignoreversion
Source: "..\assets\icons\voxdock.ico"; DestDir: "{app}"; DestName: "voxdock.ico"; Flags: ignoreversion
#ifdef BundleDir
Source: "{#BundleDir}\llama-server.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#BundleDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
#endif

[Icons]
Name: "{autoprograms}\VoxDock"; Filename: "{app}\voxdock.exe"; WorkingDir: "{app}"; IconFilename: "{app}\voxdock.ico"; AppUserModelID: "com.voxdock.app"
Name: "{autodesktop}\VoxDock"; Filename: "{app}\voxdock.exe"; WorkingDir: "{app}"; IconFilename: "{app}\voxdock.ico"; AppUserModelID: "com.voxdock.app"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\com.voxdock.app"; ValueType: string; ValueName: "DisplayName"; ValueData: "VoxDock"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\com.voxdock.app"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\voxdock.ico"
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "VoxDock"; ValueData: """{app}\voxdock.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\voxdock.exe"; Description: "Launch VoxDock"; Flags: nowait postinstall skipifsilent

[Code]
procedure CloseRunningVoxDock();
var
  ResultCode: Integer;
begin
  if Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM voxdock.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    if ResultCode = 0 then
      Sleep(400);
  end;
  if Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM vox-worker.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    if ResultCode = 0 then
      Sleep(300);
  end;
  if Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM llama-server.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    if ResultCode = 0 then
      Sleep(300);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseRunningVoxDock();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseRunningVoxDock();
  Result := True;
end;
