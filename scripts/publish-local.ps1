#Requires -Version 5.1
<#
  Publish release binaries into:
    .\release                      (portable folder in the repo)
    %LOCALAPPDATA%\Aequalis\app    (normal per-user install location)

  Running from the per-user folder also avoids process/file sandboxes that may
  apply to binaries launched from a restricted workspace.
#>
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$release = Join-Path $root "release"
$install = Join-Path $env:LOCALAPPDATA "Aequalis\app"
New-Item -ItemType Directory -Force -Path $release, $install | Out-Null

$appCandidates = @(
    (Join-Path $root "target\release\aequalis.exe"),
    "C:\aequalis-target\release\aequalis.exe"
)
$app = $appCandidates |
    Where-Object { Test-Path -LiteralPath $_ } |
    Sort-Object { (Get-Item -LiteralPath $_).LastWriteTime } -Descending |
    Select-Object -First 1
if (-not $app) {
    throw "missing aequalis.exe (run: cargo build --release -p aequalis --features custom-protocol)"
}

# The service is built with CARGO_TARGET_DIR because bundled SQLite cannot
# compile under a non-ASCII project path.
$serviceCandidates = @(
    (Join-Path $root "target\release\aequalis-svc.exe"),
    (Join-Path $env:LOCALAPPDATA "aequalis-build\release\aequalis-svc.exe"),
    "C:\aequalis-target\release\aequalis-svc.exe"
)
$service = $serviceCandidates |
    Where-Object { Test-Path -LiteralPath $_ } |
    Sort-Object { (Get-Item -LiteralPath $_).LastWriteTime } -Descending |
    Select-Object -First 1
if (-not $service) {
    throw "aequalis-svc.exe release build not found; set CARGO_TARGET_DIR and build -p aequalis-svc"
}

# A running app/service locks its image; stop them so binaries can be replaced.
$runningService = Get-Process aequalis-svc -ErrorAction SilentlyContinue
if ($runningService) {
    Write-Host "stopping running aequalis-svc to replace binaries"
    $runningService | Stop-Process -Force
}
$runningApp = Get-Process aequalis -ErrorAction SilentlyContinue
if ($runningApp) {
    Write-Host "stopping running aequalis to replace binaries"
    $runningApp | Stop-Process -Force
}
if ($runningService -or $runningApp) {
    Start-Sleep -Milliseconds 700
}

foreach ($target in @($release, $install)) {
    Copy-Item $app $target -Force
    Copy-Item $service $target -Force
}

Get-ChildItem $install | Select-Object Name, @{n='MB';e={[math]::Round($_.Length/1MB,1)}} | Format-Table -AutoSize
Write-Host "published to $install and $release"
