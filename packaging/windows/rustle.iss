; Inno Setup installer script for Rustle on Windows

#ifndef Version
  #define Version "1.0.0"
#endif

[Setup]
AppId={{8D6B5F2E-3A14-4C9E-9A77-21D98F4A1E92}
AppName=Rustle
AppVersion={#Version}
AppPublisher=webhookstudios
AppPublisherURL=https://webhookstudioapps.netlify.app
DefaultDirName={autopf}\Rustle
DefaultGroupName=Rustle
OutputDir=..\..\dist
OutputBaseFilename=Rustle-{#Version}-windows-setup
SetupIconFile=..\icons\rustle.ico
UninstallDisplayIcon={app}\rustle.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ChangesAssociations=yes

[Files]
Source: "..\..\dist\Rustle\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Rustle"; Filename: "{app}\rustle.exe"
Name: "{autodesktop}\Rustle"; Filename: "{app}\rustle.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop icon"; GroupDescription: "Additional icons:"; Flags: unchecked

[Registry]
Root: HKCU; Subkey: "Software\Classes\.rustle"; ValueType: string; ValueName: ""; ValueData: "Rustle.Song"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\Rustle.Song"; ValueType: string; ValueName: ""; ValueData: "Rustle Song"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Rustle.Song\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rustle.exe,0"
Root: HKCU; Subkey: "Software\Classes\Rustle.Song\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rustle.exe"" ""%1"""

[Run]
Filename: "{app}\rustle.exe"; Description: "Launch Rustle"; Flags: nowait postinstall skipifsilent
