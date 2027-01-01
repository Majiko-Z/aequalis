param(
  [switch]$DryRun
)

$ErrorActionPreference = 'Stop'

$gpuKey = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$ifeoKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options'
$runValue = 'Aequalis'
$journalPath = Join-Path $env:LOCALAPPDATA 'Aequalis\gpu-preference-backup.tsv'

function Get-GpuPreferenceValue([string]$Value) {
  foreach ($part in ($Value -split ';')) {
    $trimmed = $part.Trim()
    if ($trimmed.StartsWith('GpuPreference=')) {
      return $trimmed.Substring('GpuPreference='.Length)
    }
  }
  return $null
}

function Remove-GpuPreferenceValue([string]$Value) {
  $parts = @()
  foreach ($part in ($Value -split ';')) {
    $trimmed = $part.Trim()
    if ($trimmed -and -not $trimmed.StartsWith('GpuPreference=')) {
      $parts += $trimmed
    }
  }
  return ($parts -join ';')
}

if (-not (Test-Path -LiteralPath $gpuKey) -and -not (Test-Path -LiteralPath $runKey)) {
  if ($DryRun) { 'No registry items found.' }
  exit 0
}

$journal = @{}
if (Test-Path -LiteralPath $journalPath) {
  Get-Content -LiteralPath $journalPath -Encoding UTF8 | ForEach-Object {
    $line = $_.TrimEnd("`r", "`n")
    if (-not $line) { return }
    $parts = $line -split "`t", 2
    if ($parts.Count -ge 1) {
      $journal[$parts[0]] = if ($parts.Count -gt 1) { $parts[1] } else { '' }
    }
  }
}

$entries = New-Object System.Collections.ArrayList

if (Test-Path -LiteralPath $gpuKey) {
  $key = Get-Item -LiteralPath $gpuKey
  foreach ($name in $key.Property) {
    if ($name -in @('PSPath', 'PSParentPath', 'PSChildName', 'PSDrive', 'PSProvider')) {
      continue
    }
    $value = (Get-ItemProperty -LiteralPath $gpuKey -Name $name -ErrorAction SilentlyContinue).$name
    if ($value -isnot [string]) {
      continue
    }
    $current = Get-GpuPreferenceValue $value
    if ($null -eq $current) {
      continue
    }
    $hasJournal = $journal.ContainsKey($name)
    $original = if ($hasJournal) { $journal[$name] } else { $null }
    $originalLabel = if ($hasJournal) {
      if ($original) { $original } else { '未设置' }
    } else {
      '未记录'
    }
    $label = if ($hasJournal) {
      "GPU 适配器偏好：$name | 当前 $current → 恢复为 $originalLabel"
    } else {
      "GPU 适配器偏好（未由 Aequalis 记录）：$name | 当前 $current"
    }
    [void]$entries.Add([pscustomobject]@{
      Kind = 'gpu'
      Name = $name
      Current = $current
      Original = $original
      HasJournal = $hasJournal
      Checked = $hasJournal
      Label = $label
    })
  }
}

if (Test-Path -LiteralPath $runKey) {
  $run = Get-ItemProperty -LiteralPath $runKey -Name $runValue -ErrorAction SilentlyContinue
  if ($null -ne $run) {
    [void]$entries.Add([pscustomobject]@{
      Kind = 'autostart'
      Name = $runValue
      Current = '存在'
      Original = ''
      HasJournal = $false
      Checked = $true
      Label = '开机自启动：HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Aequalis'
    })
  }
}

# Optional: surface manually/third-party created IFEO priority overrides so the
# user can decide whether to remove them. Aequalis itself never writes IFEO.
if (Test-Path -LiteralPath $ifeoKey) {
  Get-ChildItem -LiteralPath $ifeoKey -ErrorAction SilentlyContinue | ForEach-Object {
    $imageKey = $_
    foreach ($valueName in @('CpuPriorityClass', 'IoPriority', 'PagePriority')) {
      $value = (Get-ItemProperty -LiteralPath $imageKey.PSPath -Name $valueName -ErrorAction SilentlyContinue).$valueName
      if ($null -ne $value) {
        [void]$entries.Add([pscustomobject]@{
          Kind = 'ifeo'
          KeyPath = $imageKey.PSPath
          Name = $valueName
          Current = [string]$value
          Original = ''
          HasJournal = $false
          Checked = $false
          Label = "手动/第三方 IFEO 优先级：$($imageKey.PSChildName) | $valueName=$value"
        })
      }
    }
  }
}

if ($entries.Count -eq 0) {
  if ($DryRun) { 'No registry items found.' }
  exit 0
}

if ($DryRun) {
  foreach ($entry in $entries) {
    $check = if ($entry.Checked) { '[x]' } else { '[ ]' }
    "$check $($entry.Label)"
  }
  exit 0
}

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AequalisUninstallWindow {
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
'@

$form = New-Object System.Windows.Forms.Form
$form.Text = 'Aequalis 卸载清理'
$form.StartPosition = 'CenterScreen'
$form.TopMost = $true
$form.Width = 820
$form.Height = 470
$form.MinimumSize = New-Object System.Drawing.Size(700, 360)

$title = New-Object System.Windows.Forms.Label
$title.Text = 'Aequalis 卸载清理：注册表项'
$title.Font = New-Object System.Drawing.Font('Microsoft YaHei UI', 12, [System.Drawing.FontStyle]::Bold)
$title.Location = New-Object System.Drawing.Point(20, 16)
$title.Size = New-Object System.Drawing.Size(760, 28)
$form.Controls.Add($title)

$hint = New-Object System.Windows.Forms.Label
$hint.Text = '以下列出 Aequalis 修改过的注册表项，以及检测到的手动/第三方 GPU、IFEO 优先级设置。勾选要在卸载时恢复/移除的项目；未勾选的保留。'
$hint.Location = New-Object System.Drawing.Point(20, 46)
$hint.Size = New-Object System.Drawing.Size(770, 36)
$form.Controls.Add($hint)

$list = New-Object System.Windows.Forms.CheckedListBox
$list.CheckOnClick = $true
$list.Location = New-Object System.Drawing.Point(20, 88)
$list.Size = New-Object System.Drawing.Size(770, 286)
$list.Anchor = [System.Windows.Forms.AnchorStyles]::Top -bor [System.Windows.Forms.AnchorStyles]::Left -bor [System.Windows.Forms.AnchorStyles]::Right -bor [System.Windows.Forms.AnchorStyles]::Bottom
for ($index = 0; $index -lt $entries.Count; $index++) {
  [void]$list.Items.Add($entries[$index].Label)
  $list.SetItemChecked($index, [bool]$entries[$index].Checked)
}
$form.Controls.Add($list)

$apply = New-Object System.Windows.Forms.Button
$apply.Text = '清理所选并继续卸载'
$apply.DialogResult = [System.Windows.Forms.DialogResult]::OK
$apply.Location = New-Object System.Drawing.Point(548, 388)
$apply.Size = New-Object System.Drawing.Size(170, 30)
$apply.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Right
$form.Controls.Add($apply)

$keep = New-Object System.Windows.Forms.Button
$keep.Text = '全部保留'
$keep.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
$keep.Location = New-Object System.Drawing.Point(728, 388)
$keep.Size = New-Object System.Drawing.Size(62, 30)
$keep.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Right
$form.Controls.Add($keep)

$form.AcceptButton = $apply
$form.CancelButton = $keep
$form.ActiveControl = $apply

# powershell.exe -WindowStyle Hidden can suppress the first WinForms window.
# Reveal it explicitly once its message loop has created the handle.
$reveal = New-Object System.Windows.Forms.Timer
$reveal.Interval = 100
$reveal.Add_Tick({
  try {
    [void][AequalisUninstallWindow]::ShowWindow($form.Handle, 5)
    [void][AequalisUninstallWindow]::SetForegroundWindow($form.Handle)
    $reveal.Stop()
  } catch {
  }
})
$reveal.Start()

$result = $form.ShowDialog()
if ($result -ne [System.Windows.Forms.DialogResult]::OK) {
  exit 0
}

$failed = @()
for ($index = 0; $index -lt $entries.Count; $index++) {
  if (-not $list.GetItemChecked($index)) {
    continue
  }
  $entry = $entries[$index]
  if ($entry.Kind -eq 'autostart') {
    Remove-ItemProperty -LiteralPath $runKey -Name $runValue -ErrorAction SilentlyContinue
    continue
  }
  if ($entry.Kind -eq 'ifeo') {
    try {
      Remove-ItemProperty -LiteralPath $entry.KeyPath -Name $entry.Name -ErrorAction Stop
    } catch {
      $failed += "$($entry.Label): $($_.Exception.Message)"
    }
    continue
  }
  $entryName = $entry.Name
  $value = (Get-ItemProperty -LiteralPath $gpuKey -Name $entryName -ErrorAction SilentlyContinue).$entryName
  if ($value -isnot [string]) {
    continue
  }
  $updated = Remove-GpuPreferenceValue $value
  if ($entry.HasJournal -and $entry.Original) {
    if ($updated) {
      $updated = "$updated;GpuPreference=$($entry.Original)"
    } else {
      $updated = "GpuPreference=$($entry.Original)"
    }
  }
  if ($updated) {
    Set-ItemProperty -LiteralPath $gpuKey -Name $entryName -Value ($updated.TrimEnd(';') + ';')
  } else {
    Remove-ItemProperty -LiteralPath $gpuKey -Name $entryName -ErrorAction SilentlyContinue
  }
}

if ($failed.Count -gt 0) {
  [void][System.Windows.Forms.MessageBox]::Show(
    ($failed -join "`n"),
    'Aequalis 卸载清理',
    [System.Windows.Forms.MessageBoxButtons]::OK,
    [System.Windows.Forms.MessageBoxIcon]::Warning
  )
}

$form.Dispose()
