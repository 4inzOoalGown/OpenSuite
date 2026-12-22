$ErrorActionPreference = 'Stop'
$driver = Join-Path $env:EdgeWebDriver 'msedgedriver.exe'
$have = ((& $driver --version) -split ' ')[3]
$key = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$wv = (Get-ItemProperty $key -ErrorAction SilentlyContinue).pv
Write-Output "WebView2 runtime $wv, msedgedriver $have"
if ($wv -and $wv -ne $have) {
  $zip = Join-Path $env:RUNNER_TEMP 'edgedriver.zip'
  Invoke-WebRequest "https://msedgedriver.microsoft.com/$wv/edgedriver_win64.zip" -OutFile $zip
  Expand-Archive $zip (Join-Path $env:RUNNER_TEMP 'edgedriver') -Force
  $driver = Join-Path $env:RUNNER_TEMP 'edgedriver\msedgedriver.exe'
  $sig = Get-AuthenticodeSignature $driver
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
    throw "msedgedriver signature not valid: $($sig.Status) $($sig.SignerCertificate.Subject)"
  }
  & $driver --version
}
"NATIVE_DRIVER=$driver" | Out-File -Append -Encoding utf8 $env:GITHUB_ENV
"NATIVE_LOG=$(Join-Path $env:RUNNER_TEMP 'msedgedriver.log')" | Out-File -Append -Encoding utf8 $env:GITHUB_ENV
