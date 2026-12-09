param([string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
try { Set-DisplayResolution -Width 3840 -Height 2160 -Force -ErrorAction Stop } catch { Write-Output "display resolution not changed: $($_.Exception.Message)" }
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Output "display $($b.Width)x$($b.Height); scale is emulated with --force-device-scale-factor, the Windows DPI setting is not changed"
$cases = @(@{ s = 1.25; sizes = '1920x1080,2560x1440' }, @{ s = 1.5; sizes = '1920x1080,2560x1440,3840x2160' }, @{ s = 2; sizes = '2560x1440,3840x2160' })
$code = 0
foreach ($c in $cases) {
  $fit = @($c.sizes -split ',' | Where-Object { $w, $h = $_ -split 'x'; [int]$w -le $b.Width -and [int]$h -le $b.Height })
  $skip = @($c.sizes -split ',' | Where-Object { $fit -notcontains $_ })
  if ($skip.Count) { Write-Output "scale $($c.s): not tested, larger than this runner's display: $($skip -join ', ')" }
  if (-not $fit.Count) { continue }
  $env:NATIVE_SIZES = $fit -join ','
  node ecosystem/tools/native-sizes.mjs $Out --scale $c.s @args
  if ($LASTEXITCODE -ne 0) { $code = 1 }
}
exit $code
