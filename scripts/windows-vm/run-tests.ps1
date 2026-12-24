# Tests ScanDisk sur un vrai Windows (exécuté dans la VM par logon.cmd).
# Compatible Windows PowerShell 5.1. Écrit tout dans <clé USB>\results\.
#
# Contenu attendu sur la clé USB :
#   bin\scandisk-cli.exe   CLI compilé en release
#   bin\tests\*.exe        binaires de test cargo (unitaires + intégration)
#   package\              (vm.sh package) paquets à tester : voir test-package.ps1
param([Parameter(Mandatory = $true)][string]$Usb)

# Clé préparée par « vm.sh package » : seulement le test des paquets.
if (Test-Path (Join-Path $Usb 'package')) {
    & (Join-Path $Usb 'test-package.ps1') -Usb $Usb
    exit 0
}

$ErrorActionPreference = 'Continue'
# Le CLI écrit en UTF-8 quand sa sortie est redirigée : PowerShell doit la lire ainsi.
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$OutputEncoding = [Text.Encoding]::UTF8
$Results = Join-Path $Usb 'results'
New-Item -ItemType Directory -Force $Results | Out-Null
$LogFile = Join-Path $Results 'results.txt'
$Work = 'C:\scandisk-work'
$script:Failures = 0

function Log([string]$Message) {
    Add-Content -Path $LogFile -Value $Message -Encoding UTF8
    Write-Output $Message
}

function Check([string]$Label, [bool]$Ok, [string]$Detail) {
    $status = if ($Ok) { 'OK   ' } else { 'ÉCHEC' }
    if (-not $Ok) { $script:Failures++ }
    Log "$status  $Label — $Detail"
}

# Valeurs de référence calculées directement avec l'API Win32, indépendamment de ScanDisk.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ScanDiskRef {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern uint GetCompressedFileSizeW(string path, out uint high);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool GetDiskFreeSpaceW(string root, out uint spc, out uint bps, out uint free, out uint total);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateFileW(string path, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetFileInformationByHandleEx(IntPtr handle, int infoClass, out FileStandardInfo info, uint size);
    [DllImport("kernel32.dll")]
    static extern bool CloseHandle(IntPtr handle);
    [StructLayout(LayoutKind.Sequential)]
    struct FileStandardInfo {
        public long AllocationSize; public long EndOfFile; public uint NumberOfLinks;
        public byte DeletePending; public byte Directory;
    }
    public static ulong Cluster(string root) {
        uint s, b, f, t;
        GetDiskFreeSpaceW(root, out s, out b, out f, out t);
        return (ulong)s * b;
    }
    // AllocationSize (FileStandardInfo) ; ulong.MaxValue si le fichier ne s'ouvre pas.
    static ulong AllocationSize(string path) {
        // FILE_READ_ATTRIBUTES, partage complet, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS.
        IntPtr handle = CreateFileW(path, 0x80, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero);
        if (handle == new IntPtr(-1)) return ulong.MaxValue;
        FileStandardInfo info;
        bool ok = GetFileInformationByHandleEx(handle, 1, out info, (uint)Marshal.SizeOf(typeof(FileStandardInfo)));
        CloseHandle(handle);
        return ok ? (ulong)info.AllocationSize : ulong.MaxValue;
    }
    // Taille sur le disque arrondie au cluster ; un fichier sous un cluster est résident dans
    // la MFT, et Windows lui compte son AllocationSize (taille arrondie à 8 octets).
    // Renvoie ulong.MaxValue si l'API échoue (ex. alias d'exécution d'applications).
    public static ulong Allocated(string path, ulong cluster) {
        uint high;
        uint low = GetCompressedFileSizeW(path, out high);
        if (low == 0xFFFFFFFF && Marshal.GetLastWin32Error() != 0) return ulong.MaxValue;
        ulong size = ((ulong)high << 32) | low;
        if (size > 0 && size < cluster) {
            ulong resident = AllocationSize(path);
            if (resident < cluster) return resident;
        }
        return (size + cluster - 1) / cluster * cluster;
    }
}
'@

# --- Préparation ----------------------------------------------------------------------
# rd sur un chemin \\?\ : supprime aussi les chemins > 260 caractères (Remove-Item de
# PowerShell 5.1 échoue dessus) et ne suit pas les jonctions.
if (Test-Path $Work) { cmd /c rd /s /q "\\?\$Work" }
if (Test-Path $Work) { Log "Impossible de nettoyer $Work : arrêt"; Set-Content (Join-Path $Results 'DONE') 'erreur'; exit 1 }
New-Item -ItemType Directory -Force "$Work\tmp", "$Work\cases" | Out-Null
Copy-Item -Recurse (Join-Path $Usb 'bin') "$Work\bin"
$Cli = "$Work\bin\scandisk-cli.exe"
$Cases = "$Work\cases"
$Cluster = [ScanDiskRef]::Cluster('C:\')

$os = Get-CimInstance Win32_OperatingSystem
Log "=== ScanDisk — tests Windows ($(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')) ==="
Log "Système : $($os.Caption) $($os.Version), $((Get-CimInstance Win32_Processor | Select-Object -First 1).NumberOfLogicalProcessors) processeurs logiques"
Log "Cluster C: : $Cluster octets"
Log ''

# Parcours classique (--no-mft) : ces cas vérifient son comportement, y compris les
# dossiers interdits, que la lecture directe de la MFT voit malgré les droits.
function Invoke-Scan([string]$Path, [string[]]$Extra = @()) {
    $json = "$Work\tmp\scan-$([guid]::NewGuid()).json"
    & $Cli --lang fr $Path --top 0 -q --no-mft --json $json @Extra | Out-Null
    $result = Get-Content -Raw -Encoding UTF8 $json | ConvertFrom-Json
    Remove-Item $json
    return $result
}

function Find-Node($Node, [string]$Name) {
    if ($Node.name -eq $Name) { return $Node }
    foreach ($child in @($Node.children)) {
        if ($null -ne $child) {
            $found = Find-Node $child $Name
            if ($null -ne $found) { return $found }
        }
    }
    return $null
}

function Count-Flag($Node, [string]$Flag) {
    $n = if (@($Node.flags) -contains $Flag) { 1 } else { 0 }
    foreach ($child in @($Node.children)) {
        if ($null -ne $child) { $n += Count-Flag $child $Flag }
    }
    return $n
}

function New-CompressibleFile([string]$Path, [int]$Mib) {
    $line = [Text.Encoding]::ASCII.GetBytes(('ScanDisk compressible ' * 40) + "`r`n")
    $stream = [IO.File]::Create($Path)
    $total = 0
    while ($total -lt $Mib * 1MB) { $stream.Write($line, 0, $line.Length); $total += $line.Length }
    $stream.SetLength($Mib * 1MB)
    $stream.Close()
}

function New-RandomFile([string]$Path, [int]$Bytes) {
    $data = New-Object byte[] $Bytes
    (New-Object Random 42).NextBytes($data)
    [IO.File]::WriteAllBytes($Path, $data)
}

# --- 1. Tests cargo -------------------------------------------------------------------
Log '--- Tests cargo (unitaires + intégration) ---'
$env:TEMP = "$Work\tmp"
$env:TMP = "$Work\tmp"
# Les tests d'intégration lancent le CLI au chemin fixé à la compilation, sur la machine de
# construction : vm.sh le note dans bin\tests\cargo-bin-exe.txt, et le CLI est copié au
# même chemin sur C: (un chemin « /… » désigne la racine du lecteur courant).
$binExe = "$Work\bin\tests\cargo-bin-exe.txt"
if (Test-Path $binExe) {
    $expected = (Get-Content $binExe -TotalCount 1).Trim()
    if ($expected.StartsWith('/')) { $expected = 'C:' + $expected.Replace('/', '\') }
    New-Item -ItemType Directory -Force (Split-Path $expected) | Out-Null
    Copy-Item $Cli $expected
}
Push-Location $Work
foreach ($exe in Get-ChildItem "$Work\bin\tests\*.exe") {
    $out = & $exe.FullName 2>&1 | Out-String
    $summary = ($out -split "`n" | Where-Object { $_ -match 'test result' }) -join ' '
    Check "cargo $($exe.BaseName)" ($LASTEXITCODE -eq 0) $summary.Trim()
    if ($LASTEXITCODE -ne 0) { Log $out }
}
Pop-Location
Log ''

# --- 2. Cas réels ---------------------------------------------------------------------
Log '--- Cas Windows réels ---'

# Compression NTFS classique
$d = New-Item -ItemType Directory "$Cases\ntfs"
New-CompressibleFile "$d\text.txt" 16
compact /c /q "$d\text.txt" | Out-Null
$node = Find-Node (Invoke-Scan $d).tree 'text.txt'
$ref = [ScanDiskRef]::Allocated("$d\text.txt", $Cluster)
Check 'Compression NTFS' (($node.allocated -eq $ref) -and ($node.allocated -lt $node.logical / 4)) "logique $($node.logical), allouée $($node.allocated), référence $ref"

# Compression WOF / CompactOS (point d'analyse)
$d = New-Item -ItemType Directory "$Cases\wof"
New-CompressibleFile "$d\wof.bin" 16
$compactOut = compact /c /exe:xpress8k "$d\wof.bin" 2>&1 | Out-String
$attrs = (Get-Item "$d\wof.bin").Attributes
$rawRef = [ScanDiskRef]::Allocated("$d\wof.bin", 1)
Log "  diagnostic WOF : attributs [$attrs], GetCompressedFileSizeW brut $rawRef"
Log ("  compact : " + (($compactOut -split "`n" | Where-Object { $_.Trim() }) -join ' | '))
$node = Find-Node (Invoke-Scan $d).tree 'wof.bin'
$ref = [ScanDiskRef]::Allocated("$d\wof.bin", $Cluster)
Check 'Compression WOF (CompactOS)' (($node.allocated -eq $ref) -and ($node.allocated -lt $node.logical / 2) -and -not (@($node.flags) -contains 'link')) "logique $($node.logical), allouée $($node.allocated), référence $ref, indicateurs [$(@($node.flags) -join ',')]"

# Fichier creux
$d = New-Item -ItemType Directory "$Cases\sparse"
fsutil file createnew "$d\sparse.bin" 268435456 | Out-Null
fsutil sparse setflag "$d\sparse.bin" | Out-Null
fsutil sparse setrange "$d\sparse.bin" 0 268435456 | Out-Null
$node = Find-Node (Invoke-Scan $d).tree 'sparse.bin'
$ref = [ScanDiskRef]::Allocated("$d\sparse.bin", $Cluster)
Check 'Fichier creux (256 Mio)' (($node.logical -eq 268435456) -and ($node.allocated -eq $ref) -and ($node.allocated -lt 1MB)) "logique $($node.logical), allouée $($node.allocated), référence $ref"

# Liens durs
$d = New-Item -ItemType Directory "$Cases\hardlinks"
New-RandomFile "$d\h1.bin" 100000
New-Item -ItemType HardLink -Path "$d\h2.bin" -Target "$d\h1.bin" | Out-Null
New-Item -ItemType HardLink -Path "$d\h3.bin" -Target "$d\h1.bin" | Out-Null
$tree = (Invoke-Scan $d).tree
$dups = Count-Flag $tree 'hardlink_dup'
Check 'Liens durs comptés une fois' (($tree.logical -eq 100000) -and ($tree.files -eq 3) -and ($dups -eq 2)) "total $($tree.logical), fichiers $($tree.files), doublons $dups"

# Chemin long (> 260 caractères)
$long = "\\?\$Cases\long"
for ($i = 1; $i -le 25; $i++) { $long += ('\segment_numero_{0:D2}' -f $i) }
[IO.Directory]::CreateDirectory($long) | Out-Null
New-RandomFile "$long\profond.bin" 4242
$scan = Invoke-Scan "$Cases\long"
$len = ($long.Length - 4 + '\profond.bin'.Length)
Check "Chemin long ($len caractères)" (($scan.tree.logical -eq 4242) -and ($scan.errors -eq 0) -and ($scan.tree.dirs -eq 25)) "total $($scan.tree.logical), dossiers $($scan.tree.dirs), erreurs $($scan.errors)"

# Jonctions et liens symboliques : boucle, cible externe
$d = New-Item -ItemType Directory "$Cases\links"
$outside = New-Item -ItemType Directory "$Cases\outside"
New-Item -ItemType Directory "$d\a" | Out-Null
New-RandomFile "$d\a\f.bin" 1000
New-RandomFile "$outside\ext.bin" 5000
cmd /c mklink /J "$d\a\boucle" "$d" | Out-Null
cmd /c mklink /J "$d\vers_exterieur" "$outside" | Out-Null
cmd /c mklink "$d\lien_fichier" "$d\a\f.bin" | Out-Null
$plain = Invoke-Scan $d
$follow = Invoke-Scan $d @('--follow-links')
Check 'Jonctions non suivies par défaut' (($plain.tree.logical -eq 1000) -and ($plain.errors -eq 0)) "total $($plain.tree.logical), erreurs $($plain.errors)"
Check 'Suivi des liens : boucle stoppée, cible comptée une fois' (($follow.tree.logical -eq 6000) -and ($follow.errors -eq 0)) "total $($follow.tree.logical), ignorés $(Count-Flag $follow.tree 'skipped')"

# Attribut hors ligne (comme un fichier OneDrive « en ligne uniquement »)
$d = New-Item -ItemType Directory "$Cases\offline"
New-RandomFile "$d\o.bin" 10000
# attrib +O n'existe pas sur Windows Server 2016.
[IO.File]::SetAttributes("$d\o.bin", 'Offline')
$node = Find-Node (Invoke-Scan $d).tree 'o.bin'
Check 'Attribut hors ligne détecté (cloud)' ((@($node.flags) -contains 'cloud') -and ($node.logical -eq 10000)) "indicateurs [$(@($node.flags) -join ',')]"

# Dossier inaccessible (refus explicite pour Tout le monde, y compris les administrateurs)
$d = New-Item -ItemType Directory "$Cases\denied"
New-Item -ItemType Directory "$d\secret" | Out-Null
New-RandomFile "$d\visible.bin" 700
New-RandomFile "$d\secret\cache.bin" 9000
icacls "$d\secret" /deny '*S-1-1-0:(RD)' | Out-Null
$scan = Invoke-Scan $d
$secret = Find-Node $scan.tree 'secret'
Check 'Dossier inaccessible signalé sans arrêter le scan' (($scan.errors -eq 1) -and (@($secret.flags) -contains 'error') -and ($scan.tree.logical -eq 700)) "erreurs $($scan.errors), total $($scan.tree.logical)"
icacls "$d\secret" /remove:d '*S-1-1-0' | Out-Null

# Fichier verrouillé (ouvert sans partage par un autre processus)
$d = New-Item -ItemType Directory "$Cases\locked"
New-RandomFile "$d\verrou.bin" 50000
$lock = [IO.File]::Open("$d\verrou.bin", 'Open', 'ReadWrite', 'None')
$scan = Invoke-Scan $d
$lock.Close()
Check 'Fichier verrouillé lu sans erreur' (($scan.tree.logical -eq 50000) -and ($scan.errors -eq 0)) "total $($scan.tree.logical), erreurs $($scan.errors)"
# Doublons : deux copies identiques et un faux doublon de même taille (dernier octet
# différent) ; le CLI doit trouver exactement un groupe.
$d = New-Item -ItemType Directory "$Cases\dups"
New-RandomFile "$d\original.bin" 300000
Copy-Item "$d\original.bin" "$d\copie.bin"
$bytes = [IO.File]::ReadAllBytes("$d\original.bin"); $bytes[$bytes.Length - 1] = $bytes[$bytes.Length - 1] -bxor 0xFF
[IO.File]::WriteAllBytes("$d\faux.bin", $bytes)
$out = & $Cli --lang fr $d --depth 0 --top 0 -q --duplicates --min-size 1 | Out-String
# Seule la section des doublons compte (la liste des plus gros fichiers cite tout).
$start = $out.IndexOf('Fichiers en double')
$dups = if ($start -ge 0) { $out.Substring($start) } else { '' }
$groups = if ($dups -match 'Fichiers en double : (\d+) groupes? \(') { [int]$Matches[1] } else { -1 }
Check 'Doublons : copie trouvée, faux doublon écarté' (($groups -eq 1) -and ($dups -match 'copie.bin') -and ($dups -notmatch 'faux.bin')) "$groups groupe(s)"
Check 'Doublons : « 1 groupe » au singulier' ($dups -match 'Fichiers en double : 1 groupe \(') ''
# Langues : --lang en impose l'anglais ; sans --lang, la langue de l'interface de Windows
# (français si elle est française, anglais sinon).
$en = & $Cli --lang en $d --depth 0 --top 0 -q --duplicates --min-size 1 | Out-String
Check 'CLI en anglais (--lang en)' (($en -match '(?m)^Folder\s') -and ($en -match 'Duplicate files: 1 group \(') -and ($en -notmatch 'Dossier|groupe')) ''
$uiCulture = (Get-UICulture).Name
$expected = if ($uiCulture -like 'fr*') { 'Dossier' } else { 'Folder' }
$system = & $Cli $d --depth 0 --top 0 -q | Out-String
Check 'CLI dans la langue de Windows (sans --lang)' ($system -match "(?m)^$expected\s") "interface $uiCulture, attendu $expected"
# Enregistrement, comparaison et rapport HTML sur C:\Windows (rapport copié dans les résultats).
$snap = "$Work\tmp\windows.scandisk"
$html = Join-Path $Results 'rapport.html'
& $Cli --lang fr 'C:\Windows' --depth 0 --top 0 -q --save $snap --html $html 2>&1 | Out-Null
$cmp = & $Cli --lang fr 'C:\Windows' --depth 0 --top 0 -q --compare $snap | Out-String
$snapOk = (Test-Path $snap) -and ((Get-Item $snap).Length -gt 100000)
$htmlOk = (Test-Path $html) -and ((Get-Content -Raw -Encoding UTF8 $html) -match "Rapport d'occupation disque")
Check 'Analyse enregistrée, comparée et rapport HTML' ($snapOk -and $htmlOk -and ($cmp -match 'Évolution depuis')) "analyse $((Get-Item $snap).Length) o, rapport $((Get-Item $html).Length) o"
# Poste et session : nom de l'ordinateur et utilisateur de la session dans le rapport, le
# résumé du CLI et la comparaison (les deux postes).
$computer = [regex]::Escape($env:COMPUTERNAME)
$user = [regex]::Escape($env:USERNAME)
$htmlText = Get-Content -Raw -Encoding UTF8 $html
$summary = & $Cli --lang fr 'C:\Windows\Web' --depth 0 --top 0 | Out-String
$machineOk = ($htmlText -match "Ordinateur : <b>$computer</b> · Session : <b>$user") -and
    ($summary -match "Ordinateur\s+$computer") -and ($summary -match "Session\s+$user") -and
    ($cmp -match "Avant\s+Ordinateur : $computer · Session : $user") -and
    ($cmp -match "Maintenant\s+Ordinateur : $computer · Session : $user")
Check 'Poste et session dans le rapport HTML, le résumé et la comparaison' $machineOk "$env:COMPUTERNAME, $env:USERNAME"
# Répartition par type de tout C:\ (relevé, pas un test) : part des « Autres ».
Log '--- Types de fichiers de C:\ ---'
$types = & $Cli --lang fr 'C:\' --types --depth 0 --top 0 2>$null
$inTypes = $false
foreach ($line in $types) {
    if ($line -match 'Répartition par type') { $inTypes = $true; continue }
    if ($inTypes -and $line -notmatch '^\s+\S+.*\s{2}[.(]') { Log "    $line" }
}
Log ''
# Rapport PDF d'une arborescence seule, complète (comme « Exporter cette arborescence »).
$pdf = Join-Path $Results 'rapport-users.pdf'
& $Cli --lang fr 'C:\Users' --top 0 -q --no-mft --pdf $pdf --full-tree 2>&1 | Out-Null
$pdfOk = (Test-Path $pdf) -and ([IO.File]::ReadAllBytes($pdf).Length -gt 1000)
$head = if ($pdfOk) { [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($pdf), 0, 8) } else { '' }
Check 'Rapport PDF (C:\Users, arborescence complète)' ($pdfOk -and $head -eq '%PDF-1.4') "$((Get-Item $pdf -ErrorAction SilentlyContinue).Length) o, en-tête « $head »"
Log ''

# --- 3. Interface graphique ---------------------------------------------------------
# Lance scandisk.exe sur C:\Windows, attend, capture l'écran (results\gui.png) et vérifie
# que le processus tourne toujours (échec typique : aucun moteur de rendu disponible).
Log '--- Interface graphique ---'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Save-Screen([string]$Name) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bmp)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bmp.Save((Join-Path $Results $Name), [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bmp.Dispose()
}
foreach ($case in @(@('gui.png', @('C:\Windows')), @('gui-disk.png', @('C:\')), @('gui-types.png', @('--types', 'C:\Windows')), @('gui-search.png', @('--search', 'C:\Windows')), @('gui-duplicates.png', @('--duplicates', 'C:\Windows')))) {
    $gui = Start-Process -FilePath "$Work\bin\scandisk.exe" -ArgumentList $case[1] -PassThru
    Start-Sleep -Seconds 20
    $alive = -not $gui.HasExited
    Save-Screen $case[0]
    $detail = if ($alive) { "processus actif après 20 s, capture dans $($case[0])" } else { "arrêté, code de sortie $($gui.ExitCode)" }
    Check "Interface graphique démarrée ($($case[1] -join ' '))" $alive $detail
    if ($alive) { Stop-Process -Id $gui.Id -Force; Start-Sleep -Seconds 2 }
}
Log ''

# --- 3 bis. Lecture directe de la MFT (session administrateur) ---------------------------
# Mêmes dossiers lus des deux façons : fichiers, dossiers et taille logique doivent être
# identiques. La taille allouée n'est pas comparée ici (voir la section 5).
Log '--- Lecture directe de la MFT ---'
function Get-Totals([string]$Path, [string[]]$Extra) {
    $json = "$Work\tmp\totals-$([guid]::NewGuid()).json"
    $text = ''
    $t = Measure-Command { $script:lastText = & $Cli --lang fr $Path --top 0 -q --depth 0 --json $json @Extra | Out-String }
    $o = Get-Content -Raw -Encoding UTF8 $json | ConvertFrom-Json
    Remove-Item $json
    [pscustomobject]@{
        Logical = [uint64]$o.tree.logical; Allocated = [uint64]$o.tree.allocated
        Files = [uint64]$o.tree.files; Dirs = [uint64]$o.tree.dirs; Errors = [uint64]$o.errors
        Seconds = $t.TotalSeconds; Mft = ($script:lastText -match 'lecture directe NTFS')
    }
}
foreach ($dir in @('C:\Windows\WinSxS', 'C:\Program Files', $Cases, 'C:\Windows')) {
    $classic = Get-Totals $dir @('--no-mft')
    $fast = Get-Totals $dir @()
    $allocDiff = if ($classic.Allocated -gt 0) { 100.0 * ([double]$fast.Allocated - [double]$classic.Allocated) / [double]$classic.Allocated } else { 0 }
    $same = ($fast.Files -eq $classic.Files) -and ($fast.Dirs -eq $classic.Dirs) -and ($fast.Logical -eq $classic.Logical)
    $detail = "MFT {0} : {1} fichiers / {2} dossiers / {3:N0} o (alloué {4:+0.00;-0.00} %) ; classique : {5} / {6} / {7:N0} o, {8} erreur(s)" -f `
        $fast.Mft, $fast.Files, $fast.Dirs, $fast.Logical, $allocDiff, $classic.Files, $classic.Dirs, $classic.Logical, $classic.Errors
    if ($dir -eq 'C:\Windows') {
        # Le parcours classique ne peut pas lire quelques dossiers protégés : écart attendu.
        Check "MFT = classique hors dossiers protégés ($dir)" ($fast.Mft -and $fast.Files -ge $classic.Files -and $fast.Logical -ge $classic.Logical) $detail
    } else {
        Check "MFT = classique ($dir)" ($fast.Mft -and $same) $detail
    }
}
$fastTimes = @(); $classicTimes = @()
for ($i = 1; $i -le 3; $i++) {
    $fastTimes += (Get-Totals 'C:\' @()).Seconds
    $classicTimes += (Get-Totals 'C:\' @('--no-mft')).Seconds
}
Log ("Scan complet de C:\ : lecture MFT {0:N2} s, parcours classique {1:N2} s (meilleur de 3)" -f `
    ($fastTimes | Measure-Object -Minimum).Minimum, ($classicTimes | Measure-Object -Minimum).Minimum)
Log ''

# --- 4. Benchmarks --------------------------------------------------------------------
Log '--- Benchmark C:\Windows (le premier passage suit le démarrage : cache plutôt froid) ---'
for ($i = 1; $i -le 3; $i++) {
    $t = Measure-Command { & $Cli --lang fr 'C:\Windows' --depth 0 --top 0 -q | Out-Null }
    Log ("Passage {0} : {1:N2} s" -f $i, $t.TotalSeconds)
}
& $Cli --lang fr 'C:\Windows' --depth 1 --top 5 -q | ForEach-Object { Log $_ }
Log ''
# Parcours classique (sans lecture de la MFT, comme sans droits administrateur) : nombre
# de threads, et dossier « à plat » de 20 000 fichiers (cas des serveurs de fichiers).
Log '--- Benchmark du parcours classique ---'
$flat = "$Work\flat"
if (-not (Test-Path $flat)) {
    New-Item -ItemType Directory -Force $flat | Out-Null
    $bytes = New-Object byte[] 1000
    for ($i = 0; $i -lt 20000; $i++) { [IO.File]::WriteAllBytes("$flat\f$i.dat", $bytes) }
}
foreach ($case in @(@('C:\Windows', 0), @('C:\Windows', 8), @('C:\Windows', 16), @('C:\Windows', 32), @($flat, 0), @($flat, 16))) {
    $best = [double]::MaxValue
    for ($i = 0; $i -lt 2; $i++) {
        $threadArgs = if ($case[1] -gt 0) { @('--threads', "$($case[1])") } else { @() }
        $t = Measure-Command { & $Cli --lang fr $case[0] --no-mft --depth 0 --top 0 -q @threadArgs | Out-Null }
        $best = [Math]::Min($best, $t.TotalSeconds)
    }
    $label = if ($case[1] -gt 0) { "$($case[1]) threads" } else { 'threads par défaut' }
    Log ("Classique {0} ({1}) : {2:N2} s (meilleur de 2)" -f $case[0], $label, $best)
}
Log ''
Log '--- Scan complet de C:\ ---'
$t = Measure-Command { & $Cli --lang fr 'C:\' --depth 1 --top 10 -q --show-errors | ForEach-Object { Log $_ } }
Log ("Durée totale : {0:N2} s" -f $t.TotalSeconds)
Log ''

# Comparaison avec une somme naïve (sans dédoublonnage des liens durs) sur WinSxS
$naive = (Get-ChildItem 'C:\Windows\WinSxS' -Recurse -Force -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
$sxs = (Invoke-Scan 'C:\Windows\WinSxS').tree
Log ("WinSxS : ScanDisk {0:N0} o (liens durs une fois) / somme naïve Get-ChildItem {1:N0} o" -f $sxs.logical, $naive)
Log ''

# --- 5. Cohérence de la taille allouée sur un vrai arbre système ---------------------
# Taille allouée de chaque fichier de System32 et des cas de test comparée à
# GetCompressedFileSizeW. Ignorés : liens, erreurs, fichiers où l'API de référence
# échoue, et fichiers modifiés depuis le début du test (journaux vivants).
$StartTime = Get-Date
function Test-AllocConsistency([string]$Root) {
    $scan = Invoke-Scan $Root
    $stats = @{ Checked = 0; Skipped = 0; Mismatches = 0; Examples = @() }
    $stack = New-Object System.Collections.Stack
    $stack.Push(@($scan.tree, $scan.tree.name))
    while ($stack.Count -gt 0) {
        $item = $stack.Pop()
        $node = $item[0]; $path = $item[1]
        $flags = @($node.flags)
        if ($flags -contains 'dir') {
            foreach ($c in @($node.children)) {
                if ($null -ne $c) { $stack.Push(@($c, (Join-Path $path $c.name))) }
            }
            continue
        }
        if (($flags -contains 'link') -or ($flags -contains 'error')) { continue }
        $ref = [ScanDiskRef]::Allocated("\\?\$path", $Cluster)
        if ($ref -eq [uint64]::MaxValue) { $stats.Skipped++; continue }
        $stats.Checked++
        if ([uint64]$node.allocated -ne $ref) {
            $changed = (Get-Item -LiteralPath "\\?\$path" -Force -ErrorAction SilentlyContinue).LastWriteTime -ge $StartTime.AddMinutes(-5)
            if ($changed) { $stats.Skipped++; $stats.Checked--; continue }
            $stats.Mismatches++
            if ($stats.Examples.Count -lt 5) { $stats.Examples += "$path ($($node.allocated) au lieu de $ref)" }
        }
    }
    return $stats
}

Log '--- Cohérence de la taille allouée ---'
foreach ($root in 'C:\Windows\System32', $Cases) {
    $r = Test-AllocConsistency $root
    Check "Taille allouée = référence API ($root)" ($r.Mismatches -eq 0) "$($r.Checked) fichiers vérifiés, $($r.Mismatches) écart(s), $($r.Skipped) ignoré(s)"
    foreach ($e in $r.Examples) { Log "    $e" }
}
Log ''

Log "=== Terminé : $script:Failures échec(s) ==="
Set-Content -Path (Join-Path $Results 'DONE') -Value $script:Failures
