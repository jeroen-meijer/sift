[Setup]
AppId=dev.jfk.sift
AppName=Sift
AppVersion={#SiftVersion}
AppPublisher=JFK.DEV
DefaultDirName={localappdata}\Sift
DefaultGroupName=Sift
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\brand\icon.ico
UninstallDisplayIcon={app}\sift.exe
OutputDir=..\release-assets
OutputBaseFilename=Sift_Windows_x64-setup

[Files]
Source: "..\target\release\sift.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Sift"; Filename: "{app}\sift.exe"
