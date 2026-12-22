param([Parameter(Mandatory)][string]$App, [ValidateSet('nsis', 'msi')][string]$Kind = 'nsis')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$shots = Join-Path $env:RUNNER_TEMP 'native-shots'
New-Item -ItemType Directory -Force $shots | Out-Null
$pattern = if ($Kind -eq 'nsis') { 'nsis/*-setup.exe' } else { 'msi/*.msi' }
$setup = Get-ChildItem "incubator/$App/target/release/bundle/$pattern" | Select-Object -First 1
if (-not $setup) { throw "no $Kind installer for $App" }
$dir = Join-Path $env:RUNNER_TEMP "$App-$Kind-installed"
$menus = @("$env:APPDATA\Microsoft\Windows\Start Menu\Programs", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs")
$name = $setup.BaseName.Split('_')[0]
function Find-Links { @(Get-ChildItem $menus -Recurse -Filter *.lnk -ErrorAction SilentlyContinue | Where-Object { $_.BaseName -eq $name }) }
if ((Find-Links).Count) { throw "start menu entry exists before install: $((Find-Links).FullName -join ', ')" }

Write-Output "installer ($Kind): $($setup.Name)"
if ($Kind -eq 'nsis') {
  $p = Start-Process $setup.FullName -ArgumentList '/S', "/D=$dir" -Wait -PassThru
} else {
  $log = Join-Path $env:RUNNER_TEMP "$App-msi-install.log"
  $p = Start-Process msiexec.exe -ArgumentList '/i', "`"$($setup.FullName)`"", '/qn', '/norestart', "INSTALLDIR=`"$dir`"", '/l*v', "`"$log`"" -Wait -PassThru
}
if ($p.ExitCode -ne 0) { throw "installer exited with $($p.ExitCode)" }
if ($Kind -eq 'msi' -and -not (Get-ChildItem $dir -Filter *.exe -Recurse -ErrorAction SilentlyContinue)) {
  $prop = Select-String -Path $log -Pattern 'Property\(S\): INSTALLDIR = (.+)$' | Select-Object -Last 1
  if (-not $prop) { Get-Content $log -Tail 60; throw "MSI log has no INSTALLDIR" }
  Write-Output "MSI installed into $($prop.Matches[0].Groups[1].Value) (INSTALLDIR from the MSI log; the MSI reuses a folder remembered from an earlier install)"
  $dir = $prop.Matches[0].Groups[1].Value.Trim()
}
$exe = Get-ChildItem $dir -Filter *.exe -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch '^uninstall' } | Select-Object -First 1
if (-not $exe) { throw "nothing installed in $dir" }
Write-Output "installed: $($exe.FullName) ($([math]::Round($exe.Length / 1MB, 1)) MB)"
$links = Find-Links
Write-Output "start menu entries: $($links.Count) $($links.FullName -join ', ')"
if ($links.Count -lt 1) { throw 'no start menu entry' }

$proc = Start-Process $exe.FullName -PassThru
$deadline = (Get-Date).AddSeconds(45)
do { Start-Sleep -Milliseconds 500; $proc.Refresh() } until ($proc.HasExited -or $proc.MainWindowHandle -ne 0 -or (Get-Date) -gt $deadline)
if ($proc.HasExited) { throw "program exited with $($proc.ExitCode)" }
if ($proc.MainWindowHandle -eq 0) { throw 'no window after 45 s' }
Write-Output "window: '$($proc.MainWindowTitle)'"
Start-Sleep -Seconds 6
$deadline = (Get-Date).AddSeconds(30)
do {
  $wv = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.ParentProcessId -eq $proc.Id })
  if ($wv.Count) { break }
  Start-Sleep -Milliseconds 500
} until ((Get-Date) -gt $deadline)
Write-Output "WebView2 child processes: $($wv.Count) (after $([math]::Round(((Get-Date) - $deadline.AddSeconds(-30)).TotalSeconds + 6, 1)) s)"
if ($wv.Count -lt 1) { throw 'no WebView2 process belongs to the program' }
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Output "screen: $($screen.Width)x$($screen.Height)"
$bmp = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
[System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$bmp.Save((Join-Path $shots "$App-installed-$Kind-windows.png"))

$started = Get-Date
$null = $proc.CloseMainWindow()
if (-not $proc.WaitForExit(15000)) { Stop-Process -Id $proc.Id; throw 'program did not close within 15 s after its window was closed' }
Write-Output "closed: exit code $($proc.ExitCode) after $([math]::Round(((Get-Date) - $started).TotalSeconds, 1)) s"
$deadline = (Get-Date).AddSeconds(30)
while (@(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $wv.ProcessId -contains $_.ProcessId }).Count -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
Write-Output "WebView2 processes checked $([math]::Round(((Get-Date) - $deadline.AddSeconds(-30)).TotalSeconds, 1)) s after the window closed"
$alive = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $wv.ProcessId -contains $_.ProcessId })
if ($alive.Count) { throw "WebView2 processes still running after close: $($alive.Count)" }
Write-Output 'WebView2 processes ended'

if ($Kind -eq 'nsis') {
  Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -Wait
} else {
  $p = Start-Process msiexec.exe -ArgumentList '/x', "`"$($setup.FullName)`"", '/qn', '/norestart' -Wait -PassThru
  if ($p.ExitCode -ne 0) { throw "msiexec /x exited with $($p.ExitCode)" }
}
$deadline = (Get-Date).AddSeconds(30)
while ((Test-Path $exe.FullName) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
if (Test-Path $exe.FullName) { throw 'program still present after uninstall' }
if ((Find-Links).Count) { throw "start menu entry left behind: $((Find-Links).FullName -join ', ')" }
Write-Output "uninstalled ($Kind): program and start menu entry removed"
