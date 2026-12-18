#ifndef AppVersion
  #define AppVersion "0.25.3"
#endif

[Setup]
AppId={{8F4C9E21-5B7A-4D19-9E3A-7C2F19777001}
AppName=VectorCraft 라벨 검수기
AppVersion={#AppVersion}
AppPublisher=twkim9777
DefaultDirName={autopf}\VectorCraftInspector
DefaultGroupName=VectorCraft 라벨 검수기
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
ChangesAssociations=yes
OutputDir=..\..\dist
OutputBaseFilename=VectorCraft-LabelInspector-{#AppVersion}-x64-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\vectorcraft.exe

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Files]
Source: "..\..\target\release\vectorcraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\fonts\*"; DestDir: "{app}\fonts"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "..\..\LICENSE*"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\VectorCraft 라벨 검수기"; Filename: "{app}\vectorcraft.exe"

[Registry]
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.ai"; ValueType: string; ValueName: ""; ValueData: "Adobe Illustrator 라벨 도면 (.ai)"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.ai\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\vectorcraft.exe"",0"
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.ai\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\vectorcraft.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.ai\OpenWithProgids"; ValueType: string; ValueName: "VectorCraftInspector.ai"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "VectorCraft 라벨 검수기"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "AI·PDF 라벨 도면 읽기 전용 검수 및 마크업 프로그램"
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ai"; ValueData: "VectorCraftInspector.ai"
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "VectorCraftInspector.ai"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "VectorCraft 라벨 검수기"; ValueData: "Software\VectorCraftInspector\Capabilities"; Flags: uninsdeletevalue
