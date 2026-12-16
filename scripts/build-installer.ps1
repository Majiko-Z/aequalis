param(
    [switch]$SkipService,
    [switch]$Sign
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$targetDir = "C:\aequalis-target"
$env:CARGO_TARGET_DIR = $targetDir

New-Item -ItemType Directory -Path (Join-Path $root "release") -Force | Out-Null

$signingKey = Join-Path $env:USERPROFILE ".tauri\aequalis-updater.key"
if (-not (Test-Path -LiteralPath $signingKey)) {
    throw "missing updater signing key: $signingKey (run npx tauri signer generate -w `$env:USERPROFILE\.tauri\aequalis-updater.key)"
}
$env:TAURI_SIGNING_PRIVATE_KEY = $signingKey
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""

if (-not $SkipService) {
    cargo build --release -p aequalis-svc
    if ($LASTEXITCODE -ne 0) { throw "service build failed" }
    Copy-Item (Join-Path $targetDir "release\aequalis-svc.exe") `
        (Join-Path $root "release\aequalis-svc.exe") -Force
}

npm run tauri:build -- --bundles nsis
if ($LASTEXITCODE -ne 0) { throw "installer build failed" }

$bundleDir = Join-Path $targetDir "release\bundle\nsis"
$installer = Get-ChildItem $bundleDir -Filter "*-setup.exe" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $installer) { throw "installer was not produced under $bundleDir" }
Copy-Item $installer.FullName (Join-Path $root "release\$($installer.Name)") -Force
$sig = "$($installer.FullName).sig"
if (Test-Path -LiteralPath $sig) {
    Copy-Item $sig (Join-Path $root "release\$($installer.Name).sig") -Force
}

if ($Sign) {
    & (Join-Path $PSScriptRoot "sign-release.ps1")
    if ($LASTEXITCODE -ne 0) { throw "signing failed" }
}

Write-Host "installer: release\$($installer.Name)"
