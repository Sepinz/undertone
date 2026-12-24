; Makes "Undertone Setup.exe". Run installer\build.ps1, which fills in the paths.
#ifndef AppExe
  #error Run installer\build.ps1
#endif

#define Version GetVersionNumbersString(AppExe)

[Setup]
; Never change AppId: it is how a newer setup finds the older one.
AppId={{6C0F5E0B-52C1-4E0E-9B1B-7B8E0B6C4A71}
AppName=Undertone
AppVersion={#Version}
AppVerName=Undertone
VersionInfoVersion={#Version}
; Just for this person, so Windows needs no administrator password.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Undertone
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; The app holds this name while it is open. Setup and uninstall then ask to close
; it, so unsaved work is never cut off.
AppMutex=UndertoneIsOpen
CloseApplications=no
ChangesAssociations=yes
SetupIconFile=..\assets\undertone.ico
UninstallDisplayIcon={app}\Undertone.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..
OutputBaseFilename=Undertone Setup

[Tasks]
Name: desktop; Description: "Put an icon on the desktop"

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "Undertone.exe"; Flags: ignoreversion
Source: "{#Ffmpeg}\bin\ffmpeg.exe"; DestDir: "{app}\tools"; Flags: ignoreversion
Source: "{#Ffmpeg}\LICENSE"; DestDir: "{app}\tools"; DestName: "ffmpeg license.txt"; Flags: ignoreversion
; Says where the source code of ffmpeg is, which its license asks for.
Source: "{#Ffmpeg}\README.txt"; DestDir: "{app}\tools"; DestName: "ffmpeg readme.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Undertone"; Filename: "{app}\Undertone.exe"; AppUserModelID: "undertone"
Name: "{autodesktop}\Undertone"; Filename: "{app}\Undertone.exe"; AppUserModelID: "undertone"; Tasks: desktop

[Registry]
; Double-clicking a saved project opens it.
Root: HKA; Subkey: "Software\Classes\.undertone"; ValueType: string; ValueData: "Undertone.Project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Undertone.Project"; ValueType: string; ValueData: "Undertone project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Undertone.Project\DefaultIcon"; ValueType: string; ValueData: "{app}\Undertone.exe,0"
Root: HKA; Subkey: "Software\Classes\Undertone.Project\shell\open\command"; ValueType: string; ValueData: """{app}\Undertone.exe"" ""%1"""

[Run]
Filename: "{app}\Undertone.exe"; Description: "Open Undertone"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Unpacked copies of sounds, which the app makes again when needed. Projects and
; voice recordings are the person's own work and stay.
Type: files; Name: "{%TEMP}\undertone-cache\*.pcm"
Type: files; Name: "{%TEMP}\undertone-cache\*.part"
Type: dirifempty; Name: "{%TEMP}\undertone-cache"
; The natural voices, which are big and can be downloaded again.
Type: filesandordirs; Name: "{localappdata}\Undertone\Voices"
Type: dirifempty; Name: "{localappdata}\Undertone"
