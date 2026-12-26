; Copyright (C) 2026 ONIRIQUE
; SPDX-License-Identifier: GPL-3.0-or-later
; This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

; L'installeur Windows d'ONIRIQUE Studio (Inno Setup 7), fabriqué par tools/package/publier.sh :
;   ISCC /DVersion=0.1.0 /DProgramme=<exe> /O<dossier> ONIRIQUE-Studio.iss
;
; Pour un seul utilisateur, sans droits d'administrateur : le programme peut ainsi se remplacer lui-même (tools/updater).
; Ne jamais changer AppId ni le nom du fichier installé : raccourcis, mises à jour et désinstallation en dépendent.

#define Racine SourcePath + "..\..\.."
#define Exe "ONIRIQUE Studio.exe"
#define Type "OniriqueStudio.Project"

[Setup]
AppId={{0EBAC064-9932-4B2D-8C74-2FFE8D818B3C}
AppName=ONIRIQUE Studio
AppVersion={#Version}
AppVerName=ONIRIQUE Studio
AppPublisher=ONIRIQUE
AppPublisherURL=https://onirique.store/studio
AppSupportURL=https://onirique.store/support
VersionInfoVersion={#Version}
DefaultDirName={autopf}\ONIRIQUE Studio
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
ChangesAssociations=yes
Compression=lzma2/max
SolidCompression=yes
OutputBaseFilename=ONIRIQUE-Studio-Setup
SetupIconFile={#Racine}\crates\os-app\assets\lemonstudio.ico
UninstallDisplayIcon={app}\{#Exe}
WizardStyle=modern dark
WizardImageFile=cote.png
WizardSmallImageFile=coin.png

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
fr.Projet=Projet ONIRIQUE Studio
en.Projet=ONIRIQUE Studio project

[Tasks]
Name: "bureau"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
; Sans « ignoreversion » : un programme déjà mis à jour n'est jamais remplacé par un installeur plus ancien.
Source: "{#Programme}"; DestDir: "{app}"; DestName: "{#Exe}"; Flags: replacesameversion
Source: "{#Racine}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Racine}\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\ONIRIQUE Studio"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\ONIRIQUE Studio"; Filename: "{app}\{#Exe}"; Tasks: bureau

[Registry]
; Les mêmes clés que crates/os-app/src/file_assoc.rs, pour les .onir seulement : les .flp restent à FL Studio tant que la
; case des réglages n'est pas cochée.
Root: HKCU; Subkey: "Software\Classes\{#Type}"; ValueType: string; ValueData: "{cm:Projet}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#Type}\DefaultIcon"; ValueType: string; ValueData: """{app}\{#Exe}"",0"
Root: HKCU; Subkey: "Software\Classes\{#Type}\shell\open"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "ONIRIQUE Studio"
Root: HKCU; Subkey: "Software\Classes\{#Type}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.onir"; ValueType: string; ValueData: "{#Type}"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.onir\OpenWithProgids"; ValueType: string; ValueName: "{#Type}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,ONIRIQUE Studio}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Ce que la mise à jour laisse à côté du programme (tools/updater/src/swap.rs).
Type: files; Name: "{app}\*.old"
Type: files; Name: "{app}\.*.new"

[Code]
// Les .flp associés depuis les réglages du programme reviennent à celui qui les ouvrait avant (comme file_assoc.rs, « untick »).
procedure CurUninstallStepChanged(Step: TUninstallStep);
var Actuel, Avant: String;
begin
  if Step <> usUninstall then exit;
  if RegQueryStringValue(HKCU, 'Software\Classes\.flp', '', Actuel) and (CompareText(Actuel, '{#Type}') = 0) then
    if RegQueryStringValue(HKCU, 'Software\Classes\{#Type}', 'Previous', Avant) and (Avant <> '') then
      RegWriteStringValue(HKCU, 'Software\Classes\.flp', '', Avant)
    else
      RegDeleteValue(HKCU, 'Software\Classes\.flp', '');
  RegDeleteValue(HKCU, 'Software\Classes\.flp\OpenWithProgids', '{#Type}');
end;
