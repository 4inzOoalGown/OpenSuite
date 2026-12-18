param([string[]]$Apps, [switch]$Yes)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$names = @(Get-ChildItem $root -Directory | Where-Object { $_.Name -match '^open[a-z0-9]+-v' } |
  ForEach-Object { Get-ChildItem $_.FullName -Filter '*_x64-setup.exe' | Select-Object -First 1 } |
  Where-Object { $_ } | ForEach-Object { $_.Name.Split('_')[0] })
if (-not $names) { throw "Keine App-Ordner in $root gefunden. Das Skript muss im entpackten Paket liegen." }
if ($Apps) { $names = $names | Where-Object { $_.ToLowerInvariant() -in ($Apps | ForEach-Object { $_.ToLowerInvariant() }) } }

$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$installed = foreach ($k in Get-ChildItem $key -ErrorAction SilentlyContinue) {
  $p = Get-ItemProperty $k.PSPath
  if ($p.DisplayName -notin $names) { continue }
  $exe = ($p.UninstallString -replace '"', '').Trim()
  $local = [IO.Path]::GetFullPath($env:LOCALAPPDATA)
  if (-not $exe -or -not (Test-Path $exe) -or -not ([IO.Path]::GetFullPath($exe)).StartsWith($local, [StringComparison]::OrdinalIgnoreCase)) { continue }
  [pscustomobject]@{ Name = $p.DisplayName; Uninstaller = $exe }
}
if (-not $installed) { Write-Host 'Keine der Test-Apps ist fuer diesen Benutzer installiert.'; return }
Write-Host 'Diese Apps werden deinstalliert (ihre Datenordner bleiben erhalten):'
$installed | ForEach-Object { Write-Host "  $($_.Name)" }
if (-not $Yes) {
  $answer = Read-Host 'Deinstallieren? (j/n)'
  if ($answer -notmatch '^(j|ja|y|yes)$') { Write-Host 'Abgebrochen.'; return }
}
$failed = 0
foreach ($i in $installed) {
  Write-Host "Entferne $($i.Name) ..."
  Start-Process $i.Uninstaller -ArgumentList '/S' -Wait
  $deadline = (Get-Date).AddSeconds(30)
  while ((Test-Path $i.Uninstaller) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
  if (Test-Path $i.Uninstaller) { Write-Warning "$($i.Name) wurde nicht vollstaendig entfernt."; $failed++ }
}
Write-Host "Fertig: $(@($installed).Count - $failed) entfernt, $failed nicht entfernt."
if ($failed) { exit 1 }
