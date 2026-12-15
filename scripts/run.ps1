#Requires -Version 5.1
<#
  Launch the packaged build without any console window.
  Prefers %LOCALAPPDATA%\Aequalis\app, falls back to .\release.
#>
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$install = Join-Path $env:LOCALAPPDATA "Aequalis\app"

$app = Join-Path $install "aequalis.exe"
$svc = Join-Path $install "aequalis-svc.exe"
if (-not (Test-Path -LiteralPath $app)) {
    $app = Join-Path $root "release\aequalis.exe"
    $svc = Join-Path $root "release\aequalis-svc.exe"
}
if (-not (Test-Path -LiteralPath $app)) {
    throw "release build not found (run scripts\publish-local.ps1 first)"
}

if (-not (Get-Process aequalis-svc -ErrorAction SilentlyContinue)) {
    if (Test-Path -LiteralPath $svc) {
        Start-Process -FilePath $svc -WorkingDirectory (Split-Path -Parent $svc) -WindowStyle Hidden
        Start-Sleep -Milliseconds 900
    }
}

Start-Process -FilePath $app -WorkingDirectory (Split-Path -Parent $app)
