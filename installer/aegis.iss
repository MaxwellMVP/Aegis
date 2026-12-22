#define MyAppName "Aegis"
#ifndef MyAppVersion
  #define MyAppVersion "0.7.1"
#endif
#define MyAppPublisher "MaxwellMVP"
#define MyAppURL "https://github.com/MaxwellMVP/Aegis"
#define MyAppExeName "aegis.exe"

[Setup]
AppId={{8D6E4A7B-4F3D-4A5E-9D6C-1B2E3F4A5C6D}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Aegis-{#MyAppVersion}-Windows-x64-Setup
SetupIconFile=..\frontend\aegis.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "connectbrowser"; Description: "Підключити інтеграцію з браузером (запустити Connect-Browser і додати розширення)"; GroupDescription: "Інтеграція з браузером"; Flags: checkedonce

[Files]
Source: "..\target\release\aegis.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\Browser-Native-Host.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\Connect-Browser.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\Connect-Browser.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\extension\*"; DestDir: "{app}\extension"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\Connect-Browser.ps1"""; Tasks: connectbrowser; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Flags: nowait; Check: IsAutoUpdate

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\Connect-Browser.ps1"" -Disconnect"; Flags: runhidden waituntilterminated; RunOnceId: "DisconnectBrowser"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\aegis.exe.WebView2"
Type: dirifempty; Name: "{app}"

[Code]
function FindBrowserExe(const ExeName: string): string;
var
  RegPath, Candidate: string;
begin
  Result := '';
  RegPath := 'SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\' + ExeName;
  if RegQueryStringValue(HKLM, RegPath, '', Candidate) and FileExists(Candidate) then
  begin
    Result := Candidate;
    Exit;
  end;
  if RegQueryStringValue(HKCU, RegPath, '', Candidate) and FileExists(Candidate) then
  begin
    Result := Candidate;
    Exit;
  end;
end;

procedure OpenExtensionSetup;
var
  BrowserExe, ExtDir: string;
  ResultCode: Integer;
begin
  ExtDir := ExpandConstant('{app}\extension');
  BrowserExe := FindBrowserExe('brave.exe');
  if BrowserExe <> '' then
    Exec(BrowserExe, 'brave://extensions', '', SW_SHOWNORMAL, ewNoWait, ResultCode)
  else
  begin
    BrowserExe := FindBrowserExe('chrome.exe');
    if BrowserExe <> '' then
      Exec(BrowserExe, 'chrome://extensions', '', SW_SHOWNORMAL, ewNoWait, ResultCode)
    else
    begin
      BrowserExe := FindBrowserExe('msedge.exe');
      if BrowserExe <> '' then
        Exec(BrowserExe, 'edge://extensions', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
    end;
  end;
  Exec('explorer.exe', '/select,"' + ExtDir + '"', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
end;

function IsAutoUpdate: Boolean;
begin
  Result := ExpandConstant('{param:AUTOUPDATE|0}') = '1';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('connectbrowser') and not IsAutoUpdate then
  begin
    OpenExtensionSetup;
  end;
end;
