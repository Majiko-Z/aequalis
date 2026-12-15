#Requires -Version 5.1
<#
  Install Aequalis as a Windows service (requires an elevated shell).

  The service runs as LocalSystem so it can manage every user's processes and
  start before logon. ETW realtime tracing and protected-process access need
  that identity.
#>
param(
    [string]$ExePath = "$env:LOCALAPPDATA\Aequalis\app\aequalis-svc.exe",
    [string]$ServiceName = "AequalisSvc",
    [string]$DisplayName = "Aequalis Process Service",
    [switch]$StartNow
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $ExePath)) {
    throw "service binary not found: $ExePath"
}

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "administrator rights required (run this script from an elevated shell)"
}

# Stop the per-user console service so the SCM service can own the pipe.
Stop-Service -Name $ServiceName -Force -ErrorAction SilentlyContinue
Get-Process -Name aequalis-svc -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 600

# Preserve rules/ledger across the SYSTEM profile switch on first install.
$dataSource = Join-Path $env:LOCALAPPDATA "Aequalis"
$dataTarget = Join-Path $env:SystemRoot "System32\config\systemprofile\AppData\Local\Aequalis"
if ((Test-Path -LiteralPath (Join-Path $dataSource "aequalis.db")) -and
    -not (Test-Path -LiteralPath (Join-Path $dataTarget "aequalis.db"))) {
    New-Item -ItemType Directory -Force -Path $dataTarget | Out-Null
    Get-ChildItem -LiteralPath $dataSource -Filter "aequalis.db*" |
        Copy-Item -Destination $dataTarget -Force
    Write-Host "copied ledger to $dataTarget"
}

$existing = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if ($existing) {
    Write-Host "service $ServiceName already exists; stopping and replacing"
    if ($existing.Status -ne "Stopped") {
        Stop-Service -Name $ServiceName -Force
    }
    sc.exe delete $ServiceName | Out-Null
    Start-Sleep -Seconds 1
}

$binaryPath = '"' + $ExePath + '" --service'
New-Service -Name $ServiceName -BinaryPathName $binaryPath -DisplayName $DisplayName -StartupType Automatic | Out-Null
sc.exe description $ServiceName "Aequalis process scheduling workbench: sampling, rules and undo." | Out-Null
sc.exe failure $ServiceName reset= 86400 actions= restart/2000/restart/5000/restart/15000 | Out-Null

Write-Host "installed $ServiceName -> $binaryPath"
if ($StartNow) {
    Start-Service -Name $ServiceName
    Get-Service -Name $ServiceName | Format-List Name, Status, StartType
}
