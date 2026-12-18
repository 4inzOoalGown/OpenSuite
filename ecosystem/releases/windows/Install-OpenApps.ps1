param([string[]]$Apps, [switch]$List, [switch]$Yes)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$sumsFile = Join-Path $root 'SHA256SUMS-all.txt'
if (-not (Test-Path $sumsFile)) { throw "SHA256SUMS-all.txt fehlt in $root. Bitte das ganze Paket entpacken." }
$sums = @{}
foreach ($line in Get-Content $sumsFile) {
  if ($line -match '^([0-9a-f]{64})\s+\*?\./(.+)$') { $sums[$Matches[2].Replace('\', '/')] = $Matches[1] }
}

$found = foreach ($dir in Get-ChildItem $root -Directory | Where-Object { $_.Name -match '^(open[a-z0-9]+)-v' } | Sort-Object Name) {
  $setup = Get-ChildItem $dir.FullName -Filter '*_x64-setup.exe' | Select-Object -First 1
  if (-not $setup) { continue }
  [pscustomobject]@{
    Id = $dir.Name.Split('-')[0]
    Name = $setup.Name.Split('_')[0]
    Version = $setup.Name.Split('_')[1]
    Setup = $setup
    Rel = "$($dir.Name)/$($setup.Name)"
  }
}
if (-not $found) { throw "Keine Installationsdateien gefunden in $root." }
if ($Apps) {
  $want = $Apps | ForEach-Object { $_.ToLowerInvariant() }
  $unknown = $want | Where-Object { $_ -notin $found.Id -and $_ -notin ($found.Name | ForEach-Object { $_.ToLowerInvariant() }) }
  if ($unknown) { throw "Unbekannt: $($unknown -join ', '). Verfuegbar: $($found.Id -join ', ')" }
  $found = $found | Where-Object { $_.Id -in $want -or $_.Name.ToLowerInvariant() -in $want }
}
if ($List) { $found | Format-Table Id, Name, Version -AutoSize; return }

Write-Host "Pruefe SHA-256 von $(@($found).Count) Installationsdateien ..."
$ok = @(); $bad = @()
foreach ($a in $found) {
  $expected = $sums[$a.Rel]
  $actual = (Get-FileHash $a.Setup.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($expected -and $expected -eq $actual) { $ok += $a } else { $bad += $a; Write-Warning "$($a.Name): Pruefsumme stimmt nicht oder fehlt, wird NICHT installiert." }
}
if (-not $ok) { throw 'Keine Datei hat die Pruefung bestanden.' }

$wv = @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}') | Where-Object { Test-Path $_ }
if (-not $wv) { Write-Warning 'Die WebView2-Laufzeit wurde nicht gefunden. Die Setups versuchen sie nachzuladen (Internet noetig).' }

Write-Host ''
Write-Host 'Diese unsignierten Testversionen werden fuer deinen Benutzer installiert (keine Administratorrechte):'
$ok | ForEach-Object { Write-Host "  $($_.Name) $($_.Version)" }
Write-Host 'Es sind Prototypen. Nicht mit wichtigen echten Daten verwenden.'
if (-not $Yes) {
  $answer = Read-Host 'Installieren? (j/n)'
  if ($answer -notmatch '^(j|ja|y|yes)$') { Write-Host 'Abgebrochen.'; return }
}

$results = foreach ($a in $ok) {
  Unblock-File $a.Setup.FullName -ErrorAction SilentlyContinue
  Write-Host "Installiere $($a.Name) ..."
  $p = Start-Process $a.Setup.FullName -ArgumentList '/S' -Wait -PassThru
  $dir = Join-Path $env:LOCALAPPDATA $a.Name
  $exe = Get-ChildItem $dir -Filter *.exe -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch '^uninstall' } | Select-Object -First 1
  [pscustomobject]@{ App = $a.Name; Version = $a.Version; Ergebnis = if ($p.ExitCode -eq 0 -and $exe) { 'installiert' } else { "Fehler (Exit $($p.ExitCode))" }; Ort = $dir }
}
$results | Format-Table -AutoSize
$failed = @($results | Where-Object { $_.Ergebnis -ne 'installiert' }) + @($bad)
Write-Host "Fertig: $(@($results | Where-Object { $_.Ergebnis -eq 'installiert' }).Count) installiert, $($failed.Count) nicht installiert."
Write-Host 'Starte OpenHub (Startmenue): Die Seite "Auf diesem PC" zeigt alle installierten Apps mit Start-Knopf. Jede App steht auch einzeln im Startmenue.'
if ($failed.Count) { exit 1 }
