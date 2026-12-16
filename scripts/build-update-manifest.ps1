param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Tag = "",
    [string]$Notes = "",
    [string]$Target = "windows-x86_64"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $Tag) { $Tag = "v$Version" }

$bundleDir = "C:\aequalis-target\release\bundle\nsis"
$installer = Get-ChildItem $bundleDir -Filter "*-setup.exe" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $installer) { throw "no installer found under $bundleDir" }
$sigFile = "$($installer.FullName).sig"
if (-not (Test-Path -LiteralPath $sigFile)) {
    throw "no updater signature found: $sigFile (build with TAURI_SIGNING_PRIVATE_KEY set)"
}

$signature = (Get-Content -LiteralPath $sigFile -Raw).Trim()
$url = "https://github.com/Majiko-Z/aequalis/releases/download/$Tag/$($installer.Name)"
$manifest = [ordered]@{
    version = $Version
    notes = $Notes
    pub_date = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
        $Target = [ordered]@{
            signature = $signature
            url = $url
        }
    }
}

New-Item -ItemType Directory -Force -Path (Join-Path $root "release") | Out-Null
$output = Join-Path $root "release\latest.json"
$manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $output -Encoding UTF8
# PowerShell 5.1 emits a UTF-8 BOM; Tauri's updater expects plain JSON.
$json = Get-Content -LiteralPath $output -Raw -Encoding UTF8
[System.IO.File]::WriteAllText($output, $json, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "manifest: $output"
Write-Host "url: $url"
Write-Host "Upload $($installer.Name), $($installer.Name).sig and latest.json to the GitHub release."
