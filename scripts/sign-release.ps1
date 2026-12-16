param(
    [string]$Thumbprint = $env:AEQUALIS_CERT_THUMBPRINT,
    [string]$PfxPath = $env:AEQUALIS_PFX_PATH,
    [string]$PfxPassword = $env:AEQUALIS_PFX_PASSWORD,
    [string]$TimestampUrl = "http://timestamp.digicert.com",
    [switch]$NoTimestamp,
    [string[]]$Files
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$importedCertificate = $null
if ($PfxPath) {
    if (-not (Test-Path -LiteralPath $PfxPath)) {
        throw "PFX file not found: $PfxPath"
    }
    $secure = New-Object System.Security.SecureString
    if ($PfxPassword) {
        $secure = ConvertTo-SecureString -String $PfxPassword -AsPlainText -Force
    }
    $importedCertificate = Import-PfxCertificate -FilePath $PfxPath `
        -CertStoreLocation Cert:\CurrentUser\My -Password $secure
    $Thumbprint = $importedCertificate.Thumbprint
    Write-Host "temporarily imported certificate $($Thumbprint)"
}

if (-not $Thumbprint) {
    throw @"
No certificate thumbprint or PFX.

Pass -PfxPath/-PfxPassword (or set AEQUALIS_PFX_PATH / AEQUALIS_PFX_PASSWORD),
or install the code-signing certificate and set AEQUALIS_CERT_THUMBPRINT:

  `$env:AEQUALIS_CERT_THUMBPRINT = '0123456789ABCDEF...'
  .\scripts\sign-release.ps1

  `$env:AEQUALIS_PFX_PATH = 'C:\path\code-signing.pfx'
  `$env:AEQUALIS_PFX_PASSWORD = '...'
  .\scripts\sign-release.ps1
"@
}

$signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
if ($signtool) {
    $signtoolPath = $signtool.Source
} else {
    $candidate = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" `
        -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
        Select-Object -First 1
    if (-not $candidate) { throw "signtool.exe was not found. Install the Windows SDK." }
    $signtoolPath = $candidate.FullName
}

if (-not $Files -or $Files.Count -eq 0) {
    $appCandidates = @(
        (Join-Path $root "target\release\aequalis.exe"),
        "C:\aequalis-target\release\aequalis.exe"
    )
    $app = $appCandidates | Where-Object { Test-Path -LiteralPath $_ } |
        Sort-Object { (Get-Item -LiteralPath $_).LastWriteTime } -Descending |
        Select-Object -First 1
    $Files = @()
    if ($app) { $Files += $app }
    $Files += (Join-Path $root "release\aequalis-svc.exe")
    $installer = Get-ChildItem "C:\aequalis-target\release\bundle\nsis" `
        -Filter "*-setup.exe" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($installer) { $Files += $installer.FullName }
} else {
    # The installer fallback and default list are resolved above; explicit
    # files are used as-is.
}

try {
    foreach ($file in $Files) {
        if (-not (Test-Path -LiteralPath $file)) {
            throw "File not found: $file"
        }
        if ($TimestampUrl -and -not $NoTimestamp) {
            & $signtoolPath sign /sha1 $Thumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $file
        } else {
            & $signtoolPath sign /sha1 $Thumbprint /fd SHA256 $file
        }
        if ($LASTEXITCODE -ne 0) {
            throw "signtool failed for $file (exit $LASTEXITCODE)"
        }
        Write-Host "signed: $file"
    }
} finally {
    if ($importedCertificate) {
        Remove-Item -LiteralPath "Cert:\CurrentUser\My\$($importedCertificate.Thumbprint)" `
            -Force -ErrorAction SilentlyContinue
        Write-Host "removed temporary certificate $($importedCertificate.Thumbprint)"
    }
}
