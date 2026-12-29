$ErrorActionPreference = "Stop"

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here

Write-Host "Building lw-notes.exe (release)..."
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
} finally {
    Pop-Location
}

New-Item -ItemType Directory -Force -Path (Join-Path $root "dist") | Out-Null

$candidates = @()
$cmd = Get-Command makensis -ErrorAction SilentlyContinue
if ($cmd) { $candidates += $cmd.Source }
$candidates += @(
    (Join-Path $env:LOCALAPPDATA "tauri\NSIS-3.13\makensis.exe"),
    (Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"),
    (Join-Path $env:ProgramFiles "NSIS\makensis.exe")
)
$makensis = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $makensis) {
    throw "makensis.exe was not found. Install NSIS 3.x and make sure makensis is on PATH."
}

Write-Host "Compiling installer with $makensis ..."
Push-Location $here
try {
    & $makensis "LWNotes.nsi"
    if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
} finally {
    Pop-Location
}

Get-ChildItem (Join-Path $root "dist") -Filter "LW Notes Setup *.exe" |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1 |
    ForEach-Object { Write-Host "Installer ready: $($_.FullName) ($([math]::Round($_.Length / 1MB, 2)) MB)" }
