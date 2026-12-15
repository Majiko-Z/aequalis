#Requires -Version 5.1
<# Remove the Aequalis Windows service (requires an elevated shell). #>
param([string]$ServiceName = "AequalisSvc")

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "administrator rights required (run this script from an elevated shell)"
}

$service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if (-not $service) {
    Write-Host "service $ServiceName is not installed"
    return
}

if ($service.Status -ne "Stopped") {
    Stop-Service -Name $ServiceName -Force
}
sc.exe delete $ServiceName | Out-Null
Write-Host "removed $ServiceName"
