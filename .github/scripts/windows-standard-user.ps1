param([string]$App = 'app')
$ErrorActionPreference = 'Stop'
$root = if (Test-Path "incubator/$App/target") { "incubator/$App/target" } else { 'target' }
$setup = Get-ChildItem "$root/release/bundle/nsis/*-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "no NSIS installer for $App" }
$user = 'osstd' + (Get-Random -Maximum 99999)
$bytes = New-Object byte[] 24
[Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
$secret = ConvertTo-SecureString ([Convert]::ToBase64String($bytes) + 'a1!') -AsPlainText -Force
New-LocalUser -Name $user -Password $secret -AccountNeverExpires -PasswordNeverExpires | Out-Null
try {
  Add-LocalGroupMember -Group Users -Member $user
  $admins = @(Get-LocalGroupMember -Group Administrators | Where-Object { $_.Name -like "*\$user" })
  if ($admins.Count) { throw "$user is an administrator" }
  Write-Output "standard user $user created (member of Users only)"
  $cred = New-Object System.Management.Automation.PSCredential($user, $secret)
  $pub = Join-Path $env:PUBLIC "$App-std"
  New-Item -ItemType Directory -Force $pub | Out-Null
  Copy-Item $setup.FullName $pub
  $local = Join-Path $pub $setup.Name
  $p = Start-Process $local -ArgumentList '/S' -Credential $cred -LoadUserProfile -WorkingDirectory $pub -Wait -PassThru
  if ($p.ExitCode -ne 0) { throw "per-user install as $user failed: exit $($p.ExitCode)" }
  Write-Output "setup run as $user returned exit $($p.ExitCode)"
  $exe = $null
  $profileDir = $null
  for ($i = 0; $i -lt 45 -and -not $exe; $i++) {
    $profileDir = (Get-CimInstance Win32_UserProfile | Where-Object { $_.LocalPath -like "*\$user*" } | Select-Object -First 1).LocalPath
    if ($profileDir) {
      $exe = Get-ChildItem (Join-Path $profileDir 'AppData\Local') -Recurse -Filter '*.exe' -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -notmatch 'uninstall' -and $_.Directory.GetFiles('uninstall.exe').Count } | Select-Object -First 1
    }
    if (-not $exe) { Start-Sleep 2 }
  }
  if (-not $exe) {
    Write-Output "profile folder: $profileDir"
    if ($profileDir) { Get-ChildItem (Join-Path $profileDir 'AppData\Local') -ErrorAction SilentlyContinue | ForEach-Object { Write-Output "  $user AppData\Local\$($_.Name)" } }
    $elsewhere = @(Get-ChildItem $env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)}, 'C:\Users' -Recurse -Depth 6 -Filter "$App-app.exe" -ErrorAction SilentlyContinue)
    $elsewhere | ForEach-Object { Write-Output "  found $($_.FullName)" }
    Get-Process | Where-Object { $_.Path -like "*$App*" -or $_.Name -like '*setup*' } | ForEach-Object { Write-Output "  process $($_.Name) $($_.Path)" }
    throw "installed program not found under $profileDir after 90 s"
  }
  Write-Output "installed by the standard user's setup run: $($exe.FullName)"
  if ($exe.FullName -notlike "$profileDir*") { Write-Output 'note: installed outside the user profile (per-machine)' }
  $proc = Start-Process $exe.FullName -Credential $cred -LoadUserProfile -WorkingDirectory $exe.DirectoryName -PassThru
  Start-Sleep 20
  if ($proc.HasExited) { throw "app exited as standard user: exit $($proc.ExitCode)" }
  $kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($proc.Id)" | Where-Object { $_.Name -eq 'msedgewebview2.exe' })
  $owner = (Get-CimInstance Win32_Process -Filter "ProcessId=$($proc.Id)" | Invoke-CimMethod -MethodName GetOwner).User
  Write-Output "app running as $owner for 20 s, WebView2 child processes: $($kids.Count)"
  if ($owner -ne $user) { throw "app runs as $owner, not $user" }
  if (-not $kids.Count) { throw 'no WebView2 process started under the standard user' }
  Stop-Process -Id $proc.Id -Force
  Start-Sleep 3
  $un = Join-Path $exe.DirectoryName 'uninstall.exe'
  $u = Start-Process $un -ArgumentList '/S' -Credential $cred -LoadUserProfile -WorkingDirectory $pub -Wait -PassThru
  Start-Sleep 5
  if (Test-Path $exe.FullName) { throw "uninstall as $user left $($exe.FullName)" }
  Write-Output "uninstalled as standard user (exit $($u.ExitCode))"
} finally {
  Remove-LocalUser -Name $user -ErrorAction SilentlyContinue
  Get-CimInstance Win32_UserProfile | Where-Object { $_.LocalPath -like "*\$user*" } | Remove-CimInstance -ErrorAction SilentlyContinue
}
