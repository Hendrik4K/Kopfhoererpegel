# Baut alles: Stream-Deck-Plugin, daraus das Paket, dann die App mit dem Paket darin. Nichts wird eingespielt.
# Ergebnis in rust-neubau\fertig: Kopfhoererpegel.exe, Headphone-Level.streamDeckPlugin, dazu je eine .sha256
param([switch]$Test)   # -Test: Testfassung mit eigenem Ordner statt der echten App
$ErrorActionPreference = 'Stop'
$env:KP_ECHT = if ($Test) { $null } else { '1' }
Set-Location $PSScriptRoot
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
# Keine Ordner dieses PCs in den fertigen Dateien (Rust schreibt sonst Quellpfade hinein).
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$PSScriptRoot=kopfhoererpegel" -join [char]0x1f
$uuid = 'de.hendrik4k.kopfhoererpegel.sdPlugin'
$fertig = Join-Path $PSScriptRoot 'fertig'
$plugin = Join-Path $fertig $uuid
New-Item -ItemType Directory -Force $plugin | Out-Null

cargo build --release -j 4 --bin streamdeck
if ($LASTEXITCODE) { throw 'Plugin: Kompilierung fehlgeschlagen.' }
# Bilder, Manifest und Einstellungsseite sind dieselben wie im Original, nur die exe ist neu.
# Die Bilder liegen nicht im Repository, das C#-Skript zeichnet sie.
if (-not (Get-ChildItem "..\streamdeck\$uuid" -Recurse -Filter *.png)) { & ..\streamdeck\Bauen.ps1 }
Copy-Item -Path "..\streamdeck\$uuid\*" -Destination $plugin -Recurse -Force
Copy-Item target\release\streamdeck.exe (Join-Path $plugin 'kopfhoererpegel-streamdeck.exe') -Force
$version = [regex]::Match((Get-Content src\version.rs -Raw), 'DIESE: Version = \[(\d+), (\d+), (\d+), (\d+)\]')
$text = ($version.Groups[1..4] | ForEach-Object Value) -join '.'
$manifest = Join-Path $plugin 'manifest.json'
(Get-Content $manifest -Raw) -replace '("Version"\s*:\s*")[0-9.]+(")', "`${1}$text`${2}" | Set-Content $manifest -NoNewline

Add-Type -AssemblyName System.IO.Compression.FileSystem
$paket = Join-Path $fertig 'Headphone-Level.streamDeckPlugin'
$zip = [IO.Compression.ZipFile]::Open($paket + '.neu', 'Create')
try {
    Get-ChildItem -LiteralPath $plugin -Recurse -File | ForEach-Object {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, "$uuid/" + $_.FullName.Substring($plugin.Length + 1).Replace('\', '/')) | Out-Null
    }
} finally { $zip.Dispose() }
Move-Item ($paket + '.neu') $paket -Force

$env:KP_PLUGIN = $paket
cargo build --release -j 4 --bin kopfhoererpegel-app
if ($LASTEXITCODE) { throw 'App: Kompilierung fehlgeschlagen.' }
Copy-Item target\release\kopfhoererpegel-app.exe (Join-Path $fertig 'Kopfhoererpegel.exe') -Force
foreach ($n in 'Kopfhoererpegel.exe', 'Headphone-Level.streamDeckPlugin') {
    $summe = (Get-FileHash (Join-Path $fertig $n) -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText((Join-Path $fertig "$n.sha256"), "$summe  $n`n")
}
Get-ChildItem $fertig -File | Select-Object Name, Length
