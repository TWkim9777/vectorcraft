#ifndef AppVersion
  #define AppVersion "0.25.3-ko.10"
#endif

[Setup]
AppId={{8F4C9E21-5B7A-4D19-9E3A-7C2F19777001}
AppName=VectorCraft 한국어판
AppVersion={#AppVersion}
AppPublisher=twkim9777
DefaultDirName={autopf}\VectorCraftInspector
DefaultGroupName=VectorCraft 한국어판
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
ChangesAssociations=yes
SetupIconFile=..\..\assets\app-icon\vectorcraft.ico
OutputDir=..\..\dist
OutputBaseFilename=VectorCraft-Korean-{#AppVersion}-x64-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\vectorcraft.exe
CloseApplications=yes

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Files]
Source: "..\..\target\release\vectorcraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\fonts\*"; DestDir: "{app}\fonts"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "..\..\LICENSE*"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\assets\fonts\OFL-*.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion skipifsourcedoesntexist
Source: "update-vectorcraft-kr.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\.release-tag.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\VectorCraft 한국어판"; Filename: "{app}\vectorcraft.exe"
Name: "{autoprograms}\VectorCraft 한국어판 최신 업데이트"; Filename: "{app}\update-vectorcraft-kr.cmd"; WorkingDir: "{app}"; IconFilename: "{app}\vectorcraft.exe"

[Registry]
; .ai 더블클릭 바로 열기 연결
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.ai"; ValueType: string; ValueName: ""; ValueData: "Adobe Illustrator 도면 (.ai)"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.ai\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\vectorcraft.exe"",0"
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.ai\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\vectorcraft.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.ai"; ValueType: string; ValueName: ""; ValueData: "VectorCraftInspector.ai"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.ai\OpenWithProgids"; ValueType: string; ValueName: "VectorCraftInspector.ai"; ValueData: ""; Flags: uninsdeletevalue

; .pdf 연결 프로그램 및 더블클릭 열기 등록
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.pdf"; ValueType: string; ValueName: ""; ValueData: "PDF 도면 (.pdf)"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.pdf\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\vectorcraft.exe"",0"
Root: HKCU; Subkey: "Software\Classes\VectorCraftInspector.pdf\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\vectorcraft.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "VectorCraftInspector.pdf"; ValueData: ""; Flags: uninsdeletevalue

; Windows 10/11 기본 앱 목록 등록
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "VectorCraft 한국어판"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "AI·PDF 도면 보기, mm 측정 및 라벨 검수 프로그램"
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ai"; ValueData: "VectorCraftInspector.ai"
Root: HKCU; Subkey: "Software\VectorCraftInspector\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "VectorCraftInspector.pdf"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "VectorCraft 한국어판"; ValueData: "Software\VectorCraftInspector\Capabilities"; Flags: uninsdeletevalue