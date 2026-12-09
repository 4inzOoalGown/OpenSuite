param([Parameter(Mandatory)][string]$App)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$shots = Join-Path $env:RUNNER_TEMP 'native-shots'
New-Item -ItemType Directory -Force $shots | Out-Null
$setup = Get-ChildItem "incubator/$App/target/release/bundle/nsis/*-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "no NSIS installer for $App" }
$dir = Join-Path $env:RUNNER_TEMP "$App-installed"

Write-Output "installer: $($setup.Name)"
$p = Start-Process $setup.FullName -ArgumentList '/S', "/D=$dir" -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "installer exited with $($p.ExitCode)" }
$exe = Get-ChildItem $dir -Filter *.exe | Where-Object { $_.Name -notmatch '^uninstall' } | Select-Object -First 1
if (-not $exe) { throw "nothing installed in $dir" }
Write-Output "installed: $($exe.FullName) ($([math]::Round($exe.Length / 1MB, 1)) MB)"
$menu = Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter *.lnk | Where-Object { $_.BaseName -eq $exe.BaseName -or $_.BaseName -eq $setup.BaseName.Split('_')[0] }
Write-Output "start menu entries: $(@($menu).Count) $($menu.FullName -join ', ')"

$proc = Start-Process $exe.FullName -PassThru
$deadline = (Get-Date).AddSeconds(45)
do { Start-Sleep -Milliseconds 500; $proc.Refresh() } until ($proc.HasExited -or $proc.MainWindowHandle -ne 0 -or (Get-Date) -gt $deadline)
if ($proc.HasExited) { throw "program exited with $($proc.ExitCode)" }
if ($proc.MainWindowHandle -eq 0) { throw 'no window after 45 s' }
Write-Output "window: '$($proc.MainWindowTitle)'"
Start-Sleep -Seconds 6
$wv = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.ParentProcessId -eq $proc.Id })
Write-Output "WebView2 child processes: $($wv.Count)"
if ($wv.Count -lt 1) { throw 'no WebView2 process belongs to the program' }
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Output "screen: $($screen.Width)x$($screen.Height)"
$bmp = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
[System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$bmp.Save((Join-Path $shots "$App-installed-windows.png"))

Stop-Process -Id $proc.Id
$proc.WaitForExit(10000) | Out-Null

Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -Wait
$deadline = (Get-Date).AddSeconds(30)
while ((Test-Path $exe.FullName) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
if (Test-Path $exe.FullName) { throw 'program still present after uninstall' }
$left = @(Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter "$($exe.BaseName).lnk")
if ($left.Count) { throw "start menu entry left behind: $($left.FullName)" }
Write-Output 'uninstalled: program and start menu entry removed'
