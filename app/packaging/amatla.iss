; Windows installer for Amatla (Inno Setup 6).
; Build:  iscc /DAppVersion=0.1.0 packaging\amatla.iss   (from the app folder, after cargo build --release)
; Installs for the current user only (no administrator needed); data goes to the user folder,
; not next to the program, because there is no portable.txt.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6B6E2D43-7A1D-4C55-9E0B-A7F1A2C8D301}
AppName=Amatla
AppVersion={#AppVersion}
AppVerName=Amatla {#AppVersion}
AppPublisher=Amatla
AppPublisherURL=https://github.com/vgarcias/amatla
DefaultDirName={localappdata}\Programs\Amatla
DefaultGroupName=Amatla
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Amatla-windows-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\amatla.ico
; Logo (made by make_brand_images.py from branding/Amatla-logo.png).
SetupIconFile=amatla.ico
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-125.bmp,wizard-small-150.bmp,wizard-small-175.bmp,wizard-small-200.bmp
WizardImageFile=wizard-large-100.bmp,wizard-large-125.bmp,wizard-large-150.bmp,wizard-large-175.bmp,wizard-large-200.bmp
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\LICENSE

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\amatla.exe"; DestDir: "{app}"; DestName: "Amatla.exe"; Flags: ignoreversion
Source: "README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "amatla.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Amatla"; Filename: "{app}\Amatla.exe"; IconFilename: "{app}\amatla.ico"
Name: "{autodesktop}\Amatla"; Filename: "{app}\Amatla.exe"; IconFilename: "{app}\amatla.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\Amatla.exe"; Description: "{cm:LaunchProgram,Amatla}"; Flags: nowait postinstall skipifsilent
