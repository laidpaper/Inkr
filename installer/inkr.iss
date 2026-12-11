; Inkr's installer (Inno Setup 6): per user, no administrator rights.
;
;   cargo build --release
;   iscc installer\inkr.iss
;
; The result is target\installer\InkrSetup-<version>.exe. It is not signed, so Windows SmartScreen
; warns about it.
;
; If the Microsoft Edge WebView2 Runtime is missing (Windows 10 without it), the installer downloads
; Microsoft's Evergreen bootstrapper and runs it without administrator rights, which installs the
; runtime for the current user (P9 9.4). The bootstrapper is downloaded, not bundled. If that fails,
; Inkr still installs and explains at its first start how to get the runtime (P8 8.3).
;
; Installing over an older version replaces the program only: profiles and settings live in
; %LOCALAPPDATA%\Inkr, which the installer never touches.

#define AppName "Inkr"
; The build pipeline passes the version in.
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define AppExe "inkr.exe"
#define ProgId "InkrHTML"
#define Client "Software\Clients\StartMenuInternet\Inkr"
; Microsoft's WebView2 Evergreen bootstrapper and the key its runtime records its version under.
#define WebView2Url "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
#define WebView2Setup "MicrosoftEdgeWebview2Setup.exe"
#define WebView2Client "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

[Setup]
AppId={{7E1C9B52-3D4A-4F0B-9A61-5B2C8E4D1F73}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
DefaultDirName={localappdata}\Programs\Inkr
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=InkrSetup-{#AppVersion}
SetupIconFile=..\assets\inkr.ico
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
; A running Inkr is asked to close before its file is replaced or removed.
CloseApplications=yes

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Registry]
; What opening a web page or file with Inkr runs.
Root: HKCU; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "Inkr HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#AppExe},0"
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""
; Inkr as a browser that Windows' Default apps page can offer.
Root: HKCU; Subkey: "{#Client}"; ValueType: string; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{#Client}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#AppExe},0"
Root: HKCU; Subkey: "{#Client}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"""
Root: HKCU; Subkey: "{#Client}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"
Root: HKCU; Subkey: "{#Client}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A small, fast web browser."
Root: HKCU; Subkey: "{#Client}\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\{#AppExe},0"
Root: HKCU; Subkey: "{#Client}\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Client}\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Client}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Client}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "{#Client}\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{tmp}\{#WebView2Setup}"; Parameters: "/silent /install"; StatusMsg: "Installing the Microsoft Edge WebView2 Runtime..."; Check: WebView2Downloaded; Flags: waituntilterminated
Filename: "{app}\{#AppExe}"; Description: "Start {#AppName}"; Flags: nowait postinstall skipifsilent
; An update Inkr started itself (`/VERYSILENT /update=1`, ADR-014): start it again when done.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: IsUpdate

[Code]
var
  DownloadPage: TDownloadWizardPage;
  WebView2Ready: Boolean;

// The runtime is installed when its version ("pv") is set and not 0.0.0.0, per machine (the
// 32-bit registry view on 64-bit Windows) or per user.
function HasRuntimeVersion(RootKey: Integer; SubKey: String): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(RootKey, SubKey, 'pv', Version) and (Version <> '') and
    (Version <> '0.0.0.0');
end;

function WebView2Installed: Boolean;
begin
  Result := HasRuntimeVersion(HKLM32, 'SOFTWARE\{#WebView2Client}') or
    HasRuntimeVersion(HKCU, 'Software\{#WebView2Client}');
end;

function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:update|0}') = '1';
end;

function WebView2Downloaded: Boolean;
begin
  Result := WebView2Ready;
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage(SetupMessage(msgWizardPreparing),
    'Downloading the Microsoft Edge WebView2 Runtime, which Inkr shows pages with.', nil);
end;

// Fetches the bootstrapper before installing. A failed download does not stop the install: Inkr
// tells the user at its first start how to get the runtime.
function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID <> wpReady) or WebView2Installed then
    Exit;
  DownloadPage.Clear;
  DownloadPage.Add('{#WebView2Url}', '{#WebView2Setup}', '');
  DownloadPage.Show;
  try
    try
      DownloadPage.Download;
      WebView2Ready := True;
    except
      if not DownloadPage.AbortedByUser then
        SuppressibleMsgBox('The WebView2 Runtime could not be downloaded (' + GetExceptionMessage +
          '). Inkr will be installed and will explain how to get it.', mbInformation, MB_OK, IDOK);
    end;
  finally
    DownloadPage.Hide;
  end;
end;

// The profiles (history, bookmarks, cookies) are the user's: removed only if they say so.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and DirExists(ExpandConstant('{localappdata}\Inkr')) then
  begin
    if SuppressibleMsgBox('Also delete your Inkr data (history, bookmarks, cookies and settings)?',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(ExpandConstant('{localappdata}\Inkr'), True, True, True);
  end;
end;
