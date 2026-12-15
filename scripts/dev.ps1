#Requires -Version 5.1
<#
  Start Aequalis in development mode:
    1. sampling service (console mode, M0)
    2. Vite + Tauri desktop shell
#>
$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    # Bundled SQLite cannot compile when the target path contains non-ASCII
    # characters (MSVC D8050). Redirect the service build to an ASCII path.
    if ($root -match '[^\x00-\x7F]') {
        $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA "aequalis-build"
        Write-Host "non-ASCII project path; CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR"
    }

    if (-not (Get-Process aequalis-svc -ErrorAction SilentlyContinue)) {
        Write-Host "starting aequalis-svc ..."
        Start-Process -FilePath "cargo" -ArgumentList "run", "-p", "aequalis-svc" -WorkingDirectory $root -WindowStyle Hidden
        Start-Sleep -Milliseconds 1500
    } else {
        Write-Host "aequalis-svc already running"
    }

    Write-Host "starting Vite + Tauri ..."
    Start-Process -FilePath "npm.cmd" -ArgumentList "run", "tauri:dev" -WorkingDirectory $root
    Write-Host "Aequalis dev is starting. Close the terminal window to stop Vite/Tauri."
} finally {
    Pop-Location
}
