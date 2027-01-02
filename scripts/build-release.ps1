[CmdletBinding()]
param(
    [switch]$SkipTests,
    [string]$NotesFile = "docs\RELEASE_NOTES.txt"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo no esta en PATH. Activa Rust y el linker (ver docs\COMPILACION.md)."
}
foreach ($relative in @("bin\yt-dlp.exe", "bin\ffmpeg.exe", "docs\LEEME.txt", "docs\preview.jpg", "LICENSE")) {
    if (-not (Test-Path -LiteralPath (Join-Path $root $relative))) {
        throw "Falta el archivo requerido: $relative"
    }
}

if (-not $SkipTests) {
    & cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo test fallo con codigo $LASTEXITCODE" }
}

# El binario publicado no debe llevar la ruta personal de quien lo compiló.
$remapFlags = @(
    "--remap-path-prefix=$env:USERPROFILE=~",
    "--remap-path-prefix=$($env:USERPROFILE -replace '\\', '/')=~"
)
$flagSeparator = [char]31
if ($env:CARGO_ENCODED_RUSTFLAGS) {
    $env:CARGO_ENCODED_RUSTFLAGS = (@($env:CARGO_ENCODED_RUSTFLAGS) + $remapFlags) -join $flagSeparator
} elseif ($env:RUSTFLAGS) {
    throw "RUSTFLAGS ya esta definido. Ejecuta el empaquetado desde una terminal sin RUSTFLAGS."
} else {
    $env:CARGO_ENCODED_RUSTFLAGS = $remapFlags -join $flagSeparator
}

& cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build --release fallo con codigo $LASTEXITCODE" }

$manifestToml = Get-Content -LiteralPath "Cargo.toml" -Raw -Encoding UTF8
if ($manifestToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw "No se encontro version en Cargo.toml" }
$version = $Matches[1]
$asset = "ORBIS-$version-win64.zip"
$dist = Join-Path $root "dist"
$stage = Join-Path $dist "ORBIS"
$zip = Join-Path $dist $asset
$manifest = Join-Path $dist "ORBIS-update.json"
$checksums = Join-Path $dist "SHA256SUMS.txt"
$bytes = [System.IO.File]::ReadAllBytes((Join-Path $root $NotesFile))
$notes = [System.Text.Encoding]::UTF8.GetString($bytes).Trim()

if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path (Join-Path $stage "bin") -Force | Out-Null

Copy-Item -LiteralPath (Join-Path $root "target\release\orbis.exe") -Destination (Join-Path $stage "ORBIS.exe")
Copy-Item -LiteralPath (Join-Path $root "bin\yt-dlp.exe") -Destination (Join-Path $stage "bin\yt-dlp.exe")
Copy-Item -LiteralPath (Join-Path $root "bin\ffmpeg.exe") -Destination (Join-Path $stage "bin\ffmpeg.exe")
Copy-Item -LiteralPath (Join-Path $root "docs\LEEME.txt") -Destination (Join-Path $stage "LEEME.txt")
Copy-Item -LiteralPath (Join-Path $root "docs\preview.jpg") -Destination (Join-Path $stage "vista-previa.jpg")
Copy-Item -LiteralPath (Join-Path $root "LICENSE") -Destination (Join-Path $stage "LICENSE")

if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, [System.IO.Compression.CompressionLevel]::Optimal, $true)

$archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
try {
    # ZipFile.FullName normaliza la barra a '\' en Windows; el ZIP usa '/'.
    $entries = @($archive.Entries | ForEach-Object { $_.FullName.Replace('\', '/') })
    foreach ($required in @("ORBIS/ORBIS.exe", "ORBIS/bin/yt-dlp.exe", "ORBIS/bin/ffmpeg.exe", "ORBIS/LEEME.txt", "ORBIS/LICENSE")) {
        if ($entries -notcontains $required) { throw "El ZIP no contiene $required" }
    }
} finally {
    $archive.Dispose()
}

$zipHash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
$zipSize = (Get-Item -LiteralPath $zip).Length
$url = "https://github.com/eddydktslorp/ORBIS/releases/download/$version/$asset"
$manifestObject = [ordered]@{
    version = $version
    asset = $asset
    url = $url
    sha256 = $zipHash
    size = $zipSize
    notes = $notes
}
$json = $manifestObject | ConvertTo-Json -Depth 3
$utf8 = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($manifest, $json, $utf8)
$manifestHash = (Get-FileHash -LiteralPath $manifest -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText($checksums, "$zipHash  $asset`n$manifestHash  ORBIS-update.json`n", $utf8)

Write-Host ""
Write-Host "ORBIS $version empaquetado."
Write-Host "ZIP:      $zip ($zipSize bytes)"
Write-Host "SHA-256:  $zipHash"
Write-Host "Manifiesto: $manifest"
Write-Host "Siguiente paso: publicar $asset y ORBIS-update.json en la release $version."
