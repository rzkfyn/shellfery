; ShellFerry Native installer. Its own AppId, folder and shortcuts, so it installs beside the
; Tauri app. Unsigned. Built by .github/workflows/native.yml with /DAppVersion=x.y.z.

[Setup]
AppId=io.github.rzkfyn.shellferry.native
AppName=ShellFerry Native
AppVersion={#AppVersion}
AppPublisher=ShellFerry
DefaultDirName={autopf}\ShellFerry Native
DefaultGroupName=ShellFerry Native
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\..\LICENSE
SetupIconFile=..\..\..\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\shellferry-native.exe
OutputDir=..\dist
OutputBaseFilename=ShellFerry-Native-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\shellferry-native.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\LICENSE"; DestDir: "{app}"

[Icons]
Name: "{group}\ShellFerry Native"; Filename: "{app}\shellferry-native.exe"
Name: "{autodesktop}\ShellFerry Native"; Filename: "{app}\shellferry-native.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\shellferry-native.exe"; Description: "{cm:LaunchProgram,ShellFerry Native}"; Flags: nowait postinstall skipifsilent
