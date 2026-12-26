; Luxview installer (Inno Setup 6). Build with scripts\build-release.ps1,
; which first assembles dist\Luxview.
;
; Per-user install: no administrator rights, nothing outside the user's profile.
; The [Registry] section mirrors src\registration.rs (a test keeps them in step).

#ifndef AppVersion
  #define AppVersion "1.1.0"
#endif

[Setup]
AppId={{4F548009-1393-4F14-9B6A-17972E5C46A2}
AppName=Luxview
AppVersion={#AppVersion}
AppPublisher=Luxbane
DefaultDirName={autopf}\Luxview
DefaultGroupName=Luxview
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Luxview-Setup-{#AppVersion}
SetupIconFile=..\resources\app_icon.ico
UninstallDisplayIcon={app}\Luxview.exe
LicenseFile=..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked
Name: "defaultapps"; Description: "Open Windows &Default apps after setup, to choose Luxview for PDF files"; Flags: unchecked

[Files]
Source: "..\dist\Luxview\Luxview.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\Luxview\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\Luxview\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\Luxview\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\Luxview\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\Luxview\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Luxview"; Filename: "{app}\Luxview.exe"
Name: "{autodesktop}\Luxview"; Filename: "{app}\Luxview.exe"; Tasks: desktopicon

[Registry]
; The file type.
Root: HKCU; Subkey: "Software\Classes\Luxview.PDF"; ValueType: string; ValueName: ""; ValueData: "PDF document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Luxview.PDF\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\Luxview.exe"",0"
Root: HKCU; Subkey: "Software\Classes\Luxview.PDF\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Luxview.exe"" ""%1"""
; The program, for "Open with".
Root: HKCU; Subkey: "Software\Classes\Applications\Luxview.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Luxview"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\Luxview.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Luxview.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Applications\Luxview.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: none; ValueName: "Luxview.PDF"; Flags: uninsdeletevalue
; What Settings > Default apps lists.
Root: HKCU; Subkey: "Software\Luxview\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Luxview"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Luxview\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast PDF reader with a presenter mode"
Root: HKCU; Subkey: "Software\Luxview\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "Luxview.PDF"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Luxview"; ValueData: "Software\Luxview\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\Luxview.exe"; Description: "Start Luxview"; Flags: nowait postinstall skipifsilent
Filename: "ms-settings:defaultapps"; Tasks: defaultapps; Flags: shellexec nowait skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

