; Installateur Windows de ScanDisk (Inno Setup 6). En UTF-8 avec BOM : ISCC lit alors les accents.
; Compilé par build-windows.sh --installer, qui passe AppVersion, StageDir (dossier des
; fichiers) et IconFile (icône générée par build.rs).

#ifndef AppVersion
  #define AppVersion "0.6.1"
#endif
#ifndef StageDir
  #error StageDir doit désigner le dossier préparé par build-windows.sh
#endif
#ifndef IconFile
  #error IconFile doit désigner l'icône scandisk.ico
#endif

[Setup]
; Identifiant fixe : il relie les mises à jour et la désinstallation. Ne jamais le changer.
AppId={{6C2B5E7A-3F1D-4C8B-9E2A-7D41B0C9F3E5}
AppName=ScanDisk
AppVersion={#AppVersion}
AppVerName=ScanDisk {#AppVersion}
AppPublisher=ScanDisk
AppComments={cm:AppComment}
DefaultDirName={autopf}\ScanDisk
DefaultGroupName=ScanDisk
DisableProgramGroupPage=yes
; Sans droits administrateur par défaut (installation pour l'utilisateur) ; l'application
; peut ensuite être lancée en administrateur pour la lecture directe de la MFT.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=scandisk-{#AppVersion}-windows-x64-setup
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\scandisk.exe
UninstallDisplayName=ScanDisk
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
; Association des fichiers .scandisk : prévenir l'Explorateur du changement.
ChangesAssociations=yes
; Choix de la langue au début de l'installation, proposée d'après celle de Windows (le
; français pour un Windows en français, l'anglais sinon : première langue de la liste).
; Le choix est écrit dans scandisk-installe.txt : ScanDisk le reprend tant que la langue
; n'est pas choisie dans ses Réglages.
ShowLanguageDialog=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[CustomMessages]
english.LanguageCode=en
french.LanguageCode=fr
english.AppComment=Disk usage analysis
french.AppComment=Analyse de l'occupation disque
english.ScanWith=Scan with ScanDisk
french.ScanWith=Analyser avec ScanDisk
english.ScanFileType=ScanDisk scan
french.ScanFileType=Analyse ScanDisk

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#StageDir}\scandisk.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\scandisk-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme; Languages: english
Source: "{#StageDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion; Languages: french
Source: "{#StageDir}\LISEZMOI.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme; Languages: french
Source: "{#StageDir}\LISEZMOI.txt"; DestDir: "{app}"; Flags: ignoreversion; Languages: english
Source: "{#StageDir}\LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE.dependencies.txt"; DestDir: "{app}"; Flags: ignoreversion
; Marque la copie installée : préférences dans %APPDATA% (sans lui, mode portable). La
; langue de l'installation y est ajoutée à la fin (voir [Code]).
Source: "scandisk-installe.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\ScanDisk"; Filename: "{app}\scandisk.exe"; Comment: "{cm:AppComment}"
Name: "{autodesktop}\ScanDisk"; Filename: "{app}\scandisk.exe"; Tasks: desktopicon

[Registry]
; Double-clic sur une analyse enregistrée (.scandisk) : ouverture dans ScanDisk.
Root: HKA; Subkey: "Software\Classes\.scandisk"; ValueType: string; ValueName: ""; ValueData: "ScanDisk.Analyse"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\ScanDisk.Analyse"; ValueType: string; ValueName: ""; ValueData: "{cm:ScanFileType}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\ScanDisk.Analyse\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\scandisk.exe,0"
Root: HKA; Subkey: "Software\Classes\ScanDisk.Analyse\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\scandisk.exe"" ""%1"""
; « Analyser avec ScanDisk » dans le clic droit de l'Explorateur (D11) : sur un dossier, dans
; le fond d'un dossier ouvert et sur un lecteur. Sous Windows 11, dans « Afficher d'autres
; options ». Pour un lecteur, "C:\" arrive en C:" : ScanDisk rend la barre oblique inverse.
Root: HKA; Subkey: "Software\Classes\Directory\shell\ScanDisk"; ValueType: string; ValueName: ""; ValueData: "{cm:ScanWith}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Directory\shell\ScanDisk"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\scandisk.exe,0"
Root: HKA; Subkey: "Software\Classes\Directory\shell\ScanDisk\command"; ValueType: string; ValueName: ""; ValueData: """{app}\scandisk.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\ScanDisk"; ValueType: string; ValueName: ""; ValueData: "{cm:ScanWith}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\ScanDisk"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\scandisk.exe,0"
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\ScanDisk\command"; ValueType: string; ValueName: ""; ValueData: """{app}\scandisk.exe"" ""%V"""
Root: HKA; Subkey: "Software\Classes\Drive\shell\ScanDisk"; ValueType: string; ValueName: ""; ValueData: "{cm:ScanWith}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Drive\shell\ScanDisk"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\scandisk.exe,0"
Root: HKA; Subkey: "Software\Classes\Drive\shell\ScanDisk\command"; ValueType: string; ValueName: ""; ValueData: """{app}\scandisk.exe"" ""%1"""

[Run]
; shellexec : ScanDisk demande ensuite lui-même les droits administrateur (invite UAC),
; comme depuis le menu Démarrer.
Filename: "{app}\scandisk.exe"; Description: "{cm:LaunchProgram,ScanDisk}"; Flags: nowait postinstall skipifsilent shellexec

; Les préférences (%APPDATA%\ScanDisk) sont gardées à la désinstallation, comme le veut
; l'usage : une réinstallation les retrouve.

[Code]
// Langue choisie pour l'installation, ajoutée au marqueur (ligne « langue=fr » ou
// « langue=en ») : c'est la langue de ScanDisk au premier lancement.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SaveStringToFile(ExpandConstant('{app}\scandisk-installe.txt'), #13#10 + 'langue=' +
      ExpandConstant('{cm:LanguageCode}') + #13#10, True);
end;
