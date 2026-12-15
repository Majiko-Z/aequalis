#Requires -Version 5.1
<# Stop Aequalis app and sampling service (leaves unrelated node/Vite processes alone). #>
Get-Process aequalis, aequalis-svc -ErrorAction SilentlyContinue | ForEach-Object {
    Write-Host ("stopping {0} ({1})" -f $_.ProcessName, $_.Id)
    Stop-Process -Id $_.Id -Force
}
