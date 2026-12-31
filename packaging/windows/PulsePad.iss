[Setup]
AppId=com.pulsepad.app
AppName=PulsePad
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoProductTextVersion={#AppVersion}
AppPublisher=1137725141
AppPublisherURL=https://github.com/1137725141/pulse_pad
DefaultDirName={localappdata}\Programs\PulsePad
DefaultGroupName=PulsePad
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0
SetupArchitecture=x64
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
SetupIconFile=..\..\assets\pulse_pad.ico
UninstallDisplayIcon={app}\PulsePad.exe
OutputDir=..\..\target\windows
OutputBaseFilename=PulsePad-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
LanguageDetectionMethod=none
ShowLanguageDialog=yes
CloseApplications=no
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "zhtw"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Binary}"; DestDir: "{app}"; DestName: "PulsePad.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\LICENSES\third-party.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\ui\assets\OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\PulsePad"; Filename: "{app}\PulsePad.exe"
Name: "{userdesktop}\PulsePad"; Filename: "{app}\PulsePad.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\PulsePad.exe"; Description: "{cm:LaunchProgram,PulsePad}"; Flags: nowait postinstall skipifsilent

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  InstalledDir: String;
begin
  Result := '';
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\com.pulsepad.app_is1',
    'InstallLocation', InstalledDir) then begin
    if CompareText(RemoveBackslashUnlessRoot(InstalledDir), ExpandConstant('{app}')) <> 0 then
      Result := SetupMessage(msgInvalidPath);
  end else if FileExists(ExpandConstant('{app}\PulsePad.exe')) then
    Result := SetupMessage(msgInvalidPath);
end;
