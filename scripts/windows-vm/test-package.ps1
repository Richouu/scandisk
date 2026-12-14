# Test des paquets Windows de ScanDisk dans la VM (lancé par run-tests.ps1 quand la clé USB
# contient un dossier package\). Compatible Windows PowerShell 5.1.
#
# Contenu attendu sur la clé USB :
#   package\scandisk-<version>-windows-x64-setup.exe   installateur Inno Setup
#   package\scandisk-<version>-windows-x64.zip         archive portable
#   package\scandisk-<version>-portable.exe           exécutable seul (portable)
#
# Installe en silence pour l'utilisateur (en anglais) puis pour tous les utilisateurs (en
# français), vérifie fichiers, langue notée dans le marqueur, raccourci, association
# .scandisk et désinstallation ; vérifie aussi l'archive portable.
param([Parameter(Mandatory = $true)][string]$Usb)

$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$OutputEncoding = [Text.Encoding]::UTF8
$Results = Join-Path $Usb 'results'
New-Item -ItemType Directory -Force $Results | Out-Null
$LogFile = Join-Path $Results 'results.txt'
$Work = 'C:\scandisk-package'
$script:Failures = 0
$AppId = '{6C2B5E7A-3F1D-4C8B-9E2A-7D41B0C9F3E5}_is1'

function Log([string]$Message) {
    Add-Content -Path $LogFile -Value $Message -Encoding UTF8
    Write-Output $Message
}

function Check([string]$Label, [bool]$Ok, [string]$Detail) {
    $status = if ($Ok) { 'OK   ' } else { 'ÉCHEC' }
    if (-not $Ok) { $script:Failures++ }
    Log "$status  $Label — $Detail"
}

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Save-Screen([string]$Name) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bmp)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bmp.Save((Join-Path $Results $Name), [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bmp.Dispose()
}

function Get-Default([string]$Key) {
    $item = Get-Item -LiteralPath $Key -ErrorAction SilentlyContinue
    if ($null -eq $item) { return $null }
    return $item.GetValue('')
}

if (Test-Path $Work) { cmd /c rd /s /q "\\?\$Work" }
New-Item -ItemType Directory -Force $Work | Out-Null
$Setup = Get-ChildItem (Join-Path $Usb 'package') -Filter '*-setup.exe' | Select-Object -First 1
$Zip = Get-ChildItem (Join-Path $Usb 'package') -Filter '*-windows-x64.zip' | Select-Object -First 1

Log "=== ScanDisk — test des paquets Windows ($(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')) ==="
$Version = if ($Setup.Name -match '^scandisk-(.+)-windows-x64-setup\.exe$') { $Matches[1] } else { '?' }
Log "Installateur : $($Setup.Name) ($($Setup.Length) o) ; archive : $($Zip.Name) ($($Zip.Length) o) ; version $Version"
Log ''

# --- 1. Installateur, pour l'utilisateur puis pour tous -------------------------------
$modes = @(
    @{ Name = 'utilisateur'; Switch = '/CURRENTUSER'; Dir = "$env:LOCALAPPDATA\Programs\ScanDisk"; Hive = 'HKCU:'; Menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"; Lang = 'english'; Code = 'en'; ScanWith = 'Scan with ScanDisk' },
    @{ Name = 'tous les utilisateurs'; Switch = '/ALLUSERS'; Dir = "$env:ProgramFiles\ScanDisk"; Hive = 'HKLM:'; Menu = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs"; Lang = 'french'; Code = 'fr'; ScanWith = 'Analyser avec ScanDisk' }
)
foreach ($m in $modes) {
    Log "--- Installation ($($m.Name)) ---"
    $log = Join-Path $Results "setup-$($m.Switch.TrimStart('/').ToLower()).log"
    $p = Start-Process -FilePath $Setup.FullName -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', $m.Switch, "/LANG=$($m.Lang)", "/LOG=`"$log`"" -Wait -PassThru
    Check "Installateur terminé ($($m.Name), $($m.Lang))" ($p.ExitCode -eq 0) "code de sortie $($p.ExitCode)"
    $files = 'scandisk.exe', 'scandisk-cli.exe', 'LISEZMOI.txt', 'README.txt', 'LICENSE.txt', 'LICENSE.dependencies.txt', 'scandisk-installe.txt', 'unins000.exe'
    $missing = @($files | Where-Object { -not (Test-Path (Join-Path $m.Dir $_)) })
    Check "Fichiers installés dans $($m.Dir)" ($missing.Count -eq 0) $(if ($missing.Count) { "manquants : $($missing -join ', ')" } else { "$($files.Count) fichiers présents" })
    $marker = @(Get-Content -LiteralPath (Join-Path $m.Dir 'scandisk-installe.txt') -Encoding UTF8 | Where-Object { $_.Trim() })
    $last = if ($marker.Count) { $marker[-1].Trim() } else { '' }
    Check "Langue de l'installation notée dans le marqueur" ($last -eq "langue=$($m.Code)") "dernière ligne : $last"
    $lnk = Join-Path $m.Menu 'ScanDisk.lnk'
    Check 'Raccourci du menu Démarrer' (Test-Path $lnk) $lnk
    $classes = "$($m.Hive)\Software\Classes"
    $assoc = Get-Default "$classes\.scandisk"
    $command = Get-Default "$classes\ScanDisk.Analyse\shell\open\command"
    Check 'Association .scandisk enregistrée' (($assoc -eq 'ScanDisk.Analyse') -and ($command -like "*$($m.Dir)\scandisk.exe*")) "type « $assoc », commande : $command"
    $menuText = Get-Default "$classes\Directory\shell\ScanDisk"
    Check 'Clic droit dans la langue de l''installation' ($menuText -eq $m.ScanWith) "« $menuText »"
    $uninstall = Get-ItemProperty -LiteralPath "$($m.Hive)\Software\Microsoft\Windows\CurrentVersion\Uninstall\$AppId" -ErrorAction SilentlyContinue
    Check 'Entrée « Programmes et fonctionnalités »' ($null -ne $uninstall -and $uninstall.DisplayVersion -eq $Version) "$($uninstall.DisplayName) $($uninstall.DisplayVersion), éditeur $($uninstall.Publisher)"

    # Le CLI installé fonctionne et produit une analyse enregistrée.
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $m.Dir 'scandisk.exe'))
    Check 'Version de scandisk.exe (Propriétés › Détails)' ($info.ProductVersion -eq $Version) "produit $($info.ProductVersion), fichier $($info.FileVersion), « $($info.FileDescription) »"
    $saved = Join-Path $Work "analyse-$($m.Switch.TrimStart('/').ToLower()).scandisk"
    & (Join-Path $m.Dir 'scandisk-cli.exe') 'C:\Windows\Web' --no-mft --save $saved -q
    Check 'CLI installé : analyse enregistrée' (($LASTEXITCODE -eq 0) -and (Test-Path $saved)) "code $LASTEXITCODE, $saved"

    # Ouverture par l'association de fichiers (comme un double-clic dans l'Explorateur).
    Get-Process scandisk -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Process -FilePath $saved
    Start-Sleep -Seconds 15
    $gui = Get-Process scandisk -ErrorAction SilentlyContinue | Select-Object -First 1
    $shot = "package-open-$($m.Switch.TrimStart('/').ToLower()).png"
    Save-Screen $shot
    $path = if ($gui) { $gui.Path } else { '' }
    Check 'Version installée : pas en mode portable' ($null -ne $gui -and $gui.MainWindowTitle -notlike '*(portable)*') "titre : $($gui.MainWindowTitle)"
    Check 'Double-clic sur .scandisk ouvre ScanDisk installé' ($null -ne $gui -and $path -like "$($m.Dir)*") "processus : $path, capture $shot"
    Get-Process scandisk -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2

    Log "--- Désinstallation ($($m.Name)) ---"
    $p = Start-Process -FilePath (Join-Path $m.Dir 'unins000.exe') -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    # Le désinstallateur se recopie et finit en arrière-plan : laisser le temps au nettoyage.
    for ($i = 0; $i -lt 30 -and (Test-Path (Join-Path $m.Dir 'scandisk.exe')); $i++) { Start-Sleep -Seconds 1 }
    Check "Désinstallateur terminé ($($m.Name))" ($p.ExitCode -eq 0) "code de sortie $($p.ExitCode)"
    Start-Sleep -Seconds 3
    $left = @(Get-ChildItem $m.Dir -ErrorAction SilentlyContinue)
    Check 'Fichiers supprimés' ($left.Count -eq 0) $(if ($left.Count) { "restants : $($left.Name -join ', ')" } else { "$($m.Dir) vide ou supprimé" })
    Check 'Raccourci supprimé' (-not (Test-Path $lnk)) $lnk
    $assocLeft = (Get-Default "$classes\.scandisk") -eq 'ScanDisk.Analyse'
    $progLeft = Test-Path "$classes\ScanDisk.Analyse"
    Check 'Association .scandisk retirée' ((-not $assocLeft) -and (-not $progLeft)) "extension : $assocLeft, type : $progLeft"
    Check 'Entrée de désinstallation retirée' (-not (Test-Path -LiteralPath "$($m.Hive)\Software\Microsoft\Windows\CurrentVersion\Uninstall\$AppId")) $AppId
    Log ''
}

# --- 2. Archive portable --------------------------------------------------------------
Log '--- Archive portable ---'
Expand-Archive -LiteralPath $Zip.FullName -DestinationPath "$Work\portable" -Force
$dir = Get-ChildItem "$Work\portable" -Directory | Select-Object -First 1
$listed = @(Get-ChildItem $dir.FullName | ForEach-Object Name)
Check 'Contenu de l''archive' ($listed.Count -eq 6) ($listed -join ', ')
$readme = Get-Content -LiteralPath (Join-Path $dir.FullName 'LISEZMOI.txt') -Raw -Encoding UTF8
Check 'LISEZMOI en CRLF et accents lisibles' (($readme -match "`r`n") -and ($readme -match 'occupation disque')) "$($readme.Length) caractères"
$readme = Get-Content -LiteralPath (Join-Path $dir.FullName 'README.txt') -Raw -Encoding UTF8
Check 'README (anglais) en CRLF' (($readme -match "`r`n") -and ($readme -match 'disk usage analysis')) "$($readme.Length) caractères"
$out = & (Join-Path $dir.FullName 'scandisk-cli.exe') 'C:\Windows\Web' --no-mft --depth 0 2>&1 | Out-String
Check 'CLI portable' ($LASTEXITCODE -eq 0) ($out.Trim() -split "`n" | Select-Object -First 1)
$gui = Start-Process -FilePath (Join-Path $dir.FullName 'scandisk.exe') -ArgumentList 'C:\Windows\Web' -PassThru
Start-Sleep -Seconds 15
$alive = -not $gui.HasExited
$title = if ($alive) { (Get-Process -Id $gui.Id).MainWindowTitle } else { '' }
Save-Screen 'package-portable.png'
Check 'Mode portable reconnu (titre)' ($title -like '*(portable)*') "titre : $title"
Check 'Interface portable démarrée' $alive $(if ($alive) { 'processus actif après 15 s, capture package-portable.png' } else { "arrêtée, code $($gui.ExitCode)" })
if ($alive) { Stop-Process -Id $gui.Id -Force }
Log ''

# --- 3. Exécutable seul -----------------------------------------------------------------
Log '--- Exécutable seul (copié sans rien d''autre) ---'
$Solo = Get-ChildItem (Join-Path $Usb 'package') -Filter '*-portable.exe' | Select-Object -First 1
New-Item -ItemType Directory -Force "$Work\solo" | Out-Null
Copy-Item $Solo.FullName "$Work\solo\ScanDisk.exe"
$gui = Start-Process -FilePath "$Work\solo\ScanDisk.exe" -ArgumentList 'C:\Windows\Web' -PassThru
Start-Sleep -Seconds 15
$alive = -not $gui.HasExited
$title = if ($alive) { (Get-Process -Id $gui.Id).MainWindowTitle } else { '' }
Save-Screen 'package-solo.png'
Check 'Exécutable seul démarré, en mode portable' ($alive -and $title -like '*(portable)*') "titre : $title, capture package-solo.png"
if ($alive) { Stop-Process -Id $gui.Id -Force }
$left = @(Get-ChildItem "$Work\solo" -Force | ForEach-Object Name)
Check 'Rien d''autre que l''exécutable dans son dossier' (-not ($left -contains '.scandisk-essai-ecriture')) ($left -join ', ')
Log ''

Log "=== Terminé : $script:Failures échec(s) ==="
Set-Content -Path (Join-Path $Results 'DONE') -Value $script:Failures
