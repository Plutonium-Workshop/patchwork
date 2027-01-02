; Patchwork installer script for Inno Setup 6.
; Build with scripts\package.ps1 (preferred) or:
;   ISCC.exe installer\patchwork.iss
; Output: dist\Patchwork-Setup-<version>.exe

#define MyAppName "Patchwork"
; MyAppVersion can be overridden on the ISCC command line: /DMyAppVersion=1.2.3
#ifndef MyAppVersion
#define MyAppVersion "0.1.0"
#endif
#define MyAppPublisher "Patchwork contributors"
#define MyAppURL "https://github.com/Plutonium-Workshop/patchwork"
#define MyAppExeName "patchwork.exe"
#define MyAppAumid "Patchwork.Patchwork.Desktop"
#define MyAppMutex "Local\Patchwork.SingleInstance.Mutex"
#define MyAppProtocol "patchwork"

[Setup]
; Unique application id (keep stable across releases so upgrades work).
AppId={{7E2B1F4C-9A3D-4C6E-B0F5-2D8A6C1E4B97}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
VersionInfoVersion={#MyAppVersion}.0
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} Setup
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}

DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
; Install per-user by default (no administrator rights needed); the user may switch to
; an all-users install in the privileges dialog.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763

OutputDir=..\dist
OutputBaseFilename=Patchwork-Setup-{#MyAppVersion}
SetupIconFile=..\brandkit\app-icons\patchwork.ico
UninstallDisplayIcon={app}\icon.ico
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
; The running app holds this mutex (src\windows.rs MUTEX_NAME); Setup asks the user to
; close Patchwork before replacing files.
AppMutex={#MyAppMutex}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\brandkit\app-icons\patchwork.ico"; DestDir: "{app}"; DestName: "icon.ico"; Flags: ignoreversion
Source: "..\assets\icons\fontawesome\LICENSE.txt"; DestDir: "{app}\assets\icons\fontawesome"; Flags: ignoreversion

[Icons]
; Start Menu and desktop shortcuts carry the AppUserModelID that the app sets at
; startup (src\windows.rs APP_USER_MODEL_ID) so taskbar pins and notifications group.
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"; AppUserModelID: "{#MyAppAumid}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon; AppUserModelID: "{#MyAppAumid}"

[Registry]
; patchwork:// deep links (per-user, removed on uninstall).
Root: HKCU; Subkey: "Software\Classes\{#MyAppProtocol}"; ValueType: string; ValueName: ""; ValueData: "URL:Patchwork Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#MyAppProtocol}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\{#MyAppProtocol}"; ValueType: string; ValueName: "FriendlyTypeName"; ValueData: "Patchwork Deep Link"
Root: HKCU; Subkey: "Software\Classes\{#MyAppProtocol}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"
Root: HKCU; Subkey: "Software\Classes\{#MyAppProtocol}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""
; AppUserModelId registration entry (the app also registers this at runtime).
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#MyAppAumid}"; ValueType: string; ValueName: "DisplayName"; ValueData: "{#MyAppName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#MyAppAumid}"; ValueType: string; ValueName: "IconResource"; ValueData: "{app}\icon.ico,0"

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Leave user data (%LOCALAPPDATA%\Patchwork) in place on uninstall.
Type: dirifempty; Name: "{app}"
