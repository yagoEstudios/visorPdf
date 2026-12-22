; visorPdf installer (Inno Setup 6). Per user, no administrator rights.
; First: cargo build --release. Output: dist\visorPdf-setup.exe
; Silent install: visorPdf-setup.exe /VERYSILENT /NORESTART
#define Version "0.3.2"
#ifndef Bin
  #define Bin "..\target\release"
#endif

[Setup]
AppId={{6E0C5B0B-5D0E-4B57-9D53-9B7D2F1C8A41}
AppName=visorPdf
AppVersion={#Version}
AppPublisher=yagoEstudios
UninstallDisplayName=visorPdf
UninstallDisplayIcon={app}\visorpdf.exe
DefaultDirName={autopf}\visorPdf
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
WizardStyle=modern
SetupIconFile=..\assets\icono.ico
OutputDir=..\dist
OutputBaseFilename=visorPdf-setup
Compression=lzma2/ultra64
SolidCompression=yes
LZMANumBlockThreads=1
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#Version}

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "escritorio"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Bin}\visorpdf.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\pdfium-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\visorPdf"; Filename: "{app}\visorpdf.exe"
Name: "{autodesktop}\visorPdf"; Filename: "{app}\visorpdf.exe"; Tasks: escritorio

[Registry]
; Tipo de documento propio
Root: HKA; Subkey: "Software\Classes\visorPdf.pdf"; ValueType: string; ValueData: "PDF Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\visorPdf.pdf\DefaultIcon"; ValueType: string; ValueData: "{app}\visorpdf.exe,0"
Root: HKA; Subkey: "Software\Classes\visorPdf.pdf\shell\open\command"; ValueType: string; ValueData: """{app}\visorpdf.exe"" ""%1"""
; "Abrir con" y lista de aplicaciones predeterminadas. No cambia la que ya haya.
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "visorPdf.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\visorPdf"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\visorPdf\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "visorPdf"
Root: HKA; Subkey: "Software\visorPdf\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Lightweight PDF viewer"
Root: HKA; Subkey: "Software\visorPdf\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "visorPdf.pdf"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "visorPdf"; ValueData: "Software\visorPdf\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\visorpdf.exe"; Description: "Open visorPdf"; Flags: nowait postinstall skipifsilent
Filename: "ms-settings:defaultapps"; Description: "Choose visorPdf as the default PDF viewer"; Flags: shellexec nowait postinstall skipifsilent unchecked
